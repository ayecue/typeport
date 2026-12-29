#nullable enable
using System;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Internal.Provider.Driver.Http;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Provider.Driver.Http;

public sealed partial class HttpProvider
{
    private static readonly byte[] OpenEvent = Encoding.UTF8.GetBytes(": open\n\n");
    private static readonly byte[] AliveEvent = Encoding.UTF8.GetBytes(": alive\n\n");
    private static readonly byte[] Heartbeat = { 0 };

    private async Task PollAsync(
        HttpExchange exchange,
        Connection session,
        ulong cursor,
        int timeout,
        CancellationToken token
    )
    {
        var (records, last, _) = await session
            .CollectAsync(cursor, timeout, false, token)
            .ConfigureAwait(false);
        exchange.StatusCode = records.Length == 0 ? 204 : 200;
        if (records.Length != 0)
            exchange.SetHeader("Content-Type", Headers.Binary);
        foreach (var record in records)
            await exchange.Output.WriteAsync(record, 0, record.Length, token).ConfigureAwait(false);
        await exchange.Output.FlushAsync(token).ConfigureAwait(false);
        session.HandOff(last);
    }

    private async Task StreamAsync(
        HttpExchange exchange,
        Connection session,
        ulong cursor,
        CancellationToken token
    )
    {
        token.ThrowIfCancellationRequested();
        var events = options.Mode == HttpMode.Events;
        exchange.StatusCode = 200;
        exchange.SetHeader("Content-Type", options.Mode.ContentType);
        var output = exchange.Output;
        try
        {
            if (events)
                await output
                    .WriteAsync(OpenEvent, 0, OpenEvent.Length, token)
                    .ConfigureAwait(false);
            await output.FlushAsync(token).ConfigureAwait(false);
            while (true)
            {
                var (records, last, release) = await session
                    .CollectAsync(cursor, options.HeartbeatMilliseconds, true, token)
                    .ConfigureAwait(false);
                if (records.Length == 0)
                {
                    if (release)
                        return;
                    var heartbeat = events ? AliveEvent : Heartbeat;
                    await output
                        .WriteAsync(heartbeat, 0, heartbeat.Length, token)
                        .ConfigureAwait(false);
                }
                else
                {
                    var sequence = last - (ulong)records.Length;
                    foreach (var record in records)
                    {
                        var data = events ? EncodeEvent(++sequence, record) : record;
                        await output.WriteAsync(data, 0, data.Length, token).ConfigureAwait(false);
                    }
                }
                await output.FlushAsync(token).ConfigureAwait(false);
                cursor = last;
                session.HandOff(last);
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
            // Headers have already been sent. Closing the response releases the GET.
        }
    }

    private static byte[] EncodeEvent(ulong sequence, byte[] record)
    {
        var payload = Records.ReadBatch(record, 0, record.Length);
        var batch = payload.Slice(Records.Measure(sequence));
        return EventReader.Encode(sequence, batch);
    }
}

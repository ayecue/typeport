#nullable enable
using System;
using System.Buffers;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Internal.Provider.Driver.Http;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Provider.Driver.Http;

public sealed partial class HttpProvider
{
    private async Task OpenAsync(HttpExchange exchange, CancellationToken token)
    {
        var body = await ReadBodyAsync(exchange, token).ConfigureAwait(false);
        if (!body.HasValue)
            return;
        if (body.Value.Count == 0)
        {
            exchange.StatusCode = 400;
            return;
        }
        token.ThrowIfCancellationRequested();
        var session = Open();
        if (session == null)
        {
            exchange.StatusCode = 503;
            return;
        }
        var delivered = false;
        try
        {
            using var request = CancellationTokenSource.CreateLinkedTokenSource(
                token,
                session.CloseToken
            );
            var cancellation = request.Token;
            try
            {
                await Connection
                    .RunAsync(
                        hub,
                        () =>
                            session.Prepare(
                                hub,
                                configure,
                                transportOptions,
                                security,
                                cancellation
                            ),
                        cancellation
                    )
                    .ConfigureAwait(false);
            }
            catch (Exception) when (!token.IsCancellationRequested)
            {
                exchange.StatusCode = 503;
                return;
            }
            delivered = await PostAsync(exchange, session, body.Value, 0, true, cancellation)
                .ConfigureAwait(false);
        }
        finally
        {
            if (!delivered)
                session.Close();
            Release(session);
        }
    }

    private async Task<bool> PostAsync(
        HttpExchange exchange,
        Connection session,
        ArraySegment<byte> body,
        ulong cursor,
        bool initial,
        CancellationToken token
    )
    {
        if (!await session.ReceiveAsync(hub, body, token).ConfigureAwait(false))
        {
            exchange.StatusCode = 503;
            return false;
        }
        token.ThrowIfCancellationRequested();
        if (initial)
            exchange.SetHeader(Headers.Transport, session.Id);
        if (options.Mode == HttpMode.LongPoll)
            await PollAsync(exchange, session, cursor, 0, token).ConfigureAwait(false);
        else
        {
            exchange.StatusCode = 204;
            if (initial)
                await exchange.Output.FlushAsync(token).ConfigureAwait(false);
        }
        return true;
    }

    private async Task<ArraySegment<byte>?> ReadBodyAsync(
        HttpExchange exchange,
        CancellationToken token
    )
    {
        var limit = options.MaxBodyBytes;
        if (exchange.ContentLength > limit)
        {
            exchange.StatusCode = 413;
            return null;
        }
        using var buffer = new MemoryStream();
        var chunkSize = Math.Min(limit + 1, 8192);
        var chunk = ArrayPool<byte>.Shared.Rent(chunkSize);
        try
        {
            while (true)
            {
                var remainingBytes = limit - (int)buffer.Length;
                var bytes = await exchange
                    .Input.ReadAsync(chunk, 0, Math.Min(chunkSize, remainingBytes + 1), token)
                    .ConfigureAwait(false);
                if (bytes == 0)
                    break;
                if (bytes > remainingBytes)
                {
                    exchange.StatusCode = 413;
                    return null;
                }
                buffer.Write(chunk, 0, bytes);
            }
            var body = new ArraySegment<byte>(buffer.GetBuffer(), 0, (int)buffer.Length);
            for (var offset = 0; offset < body.Count; )
            {
                var batch = Records.ReadBatch(body.Array!, offset, body.Count);
                offset = batch.Offset + batch.Count;
            }
            return body;
        }
        catch (Exception error) when (error is InvalidDataException || error is IOException)
        {
            exchange.StatusCode = 400;
            return null;
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(chunk);
        }
    }
}

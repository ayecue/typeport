#nullable enable
using System;
using System.Buffers;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Client.Driver.Http;

public sealed partial class HttpDriver
{
    private async Task ReadDownstreamAsync()
    {
        var reopened = false;
        try
        {
            while (true)
            {
                await AwaitReadingAsync().ConfigureAwait(false);
                ulong cursor;
                lock (sync)
                    cursor = receivedCursor;
                using var request = CreateRequest(HttpMethod.Get, options.Downstream, cursor);
                using var response = await SendAsync(request).ConfigureAwait(false);
                if (!CheckStatus(response, reopened))
                    return;
                await ReadResponseAsync(response, false).ConfigureAwait(false);
                if (options.Mode == HttpMode.LongPoll)
                    continue;
                // Only a new cursor lets the next GET acknowledge records while a POST is blocked.
                lock (sync)
                    reopened = receivedCursor != cursor;
                if (!reopened)
                {
                    End(ErrorCode.ConnectionLoss, eof: true);
                    return;
                }
            }
        }
        catch (InvalidDataException)
        {
            End(ErrorCode.MalformedMessage, FailureCategory.Framing);
        }
        catch (Exception)
        {
            End(ErrorCode.ConnectionLoss, FailureCategory.Read);
        }
    }

    private async Task ReadResponseAsync(HttpResponseMessage response, bool post)
    {
        if (response.StatusCode == HttpStatusCode.NoContent)
            return;
        var mode = options.Mode;
        var empty = post && mode != HttpMode.LongPoll;
        if (
            !empty
            && !string.Equals(
                response.Content.Headers.ContentType?.MediaType,
                mode.ContentType,
                StringComparison.OrdinalIgnoreCase
            )
        )
            throw new InvalidDataException("Unexpected downstream content type");
        using var cancel = stop.Token.Register(response.Dispose);
        using var stream = await response.Content.ReadAsStreamAsync().ConfigureAwait(false);
        var events = mode == HttpMode.Events ? new EventReader(options.MaxRecordBytes) : null;
        var records =
            events == null
                ? new SequenceReader(options.MaxRecordBytes, mode == HttpMode.Stream)
                : null;
        var buffer = ArrayPool<byte>.Shared.Rent(16384);
        try
        {
            while (true)
            {
                if (!empty)
                    await AwaitReadingAsync().ConfigureAwait(false);
                var count = await stream
                    .ReadAsync(buffer, 0, buffer.Length, stop.Token)
                    .ConfigureAwait(false);
                if (count == 0)
                    break;
                if (empty)
                    throw new InvalidDataException("Unexpected streaming POST response");
                foreach (
                    var (sequence, batch) in events?.Read(buffer, count)
                        ?? records!.Read(buffer, count)
                )
                    await DeliverAsync(sequence, batch).ConfigureAwait(false);
            }
            events?.Finish();
            records?.Finish();
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(buffer);
        }
    }

    private Task AwaitReadingAsync()
    {
        lock (sync)
        {
            stop.Token.ThrowIfCancellationRequested();
            return pauseGate?.Task ?? Task.CompletedTask;
        }
    }

    private async Task DeliverAsync(ulong sequence, byte[] batch)
    {
        var target = receiver!;
        while (true)
        {
            await AwaitReadingAsync().ConfigureAwait(false);
            var delivery = new TaskCompletionSource<bool>(
                TaskCreationOptions.RunContinuationsAsynchronously
            );
            using var cancel = stop.Token.Register(() => delivery.TrySetCanceled());
            if (
                !target.Hub.Post(() =>
                {
                    lock (sync)
                    {
                        if (IsClosed || sequence <= receivedCursor)
                        {
                            delivery.TrySetResult(true);
                            return;
                        }
                        if (pauseGate != null)
                        {
                            delivery.TrySetResult(false);
                            return;
                        }
                        if (sequence != receivedCursor + 1)
                        {
                            // Poll and POST can overtake one another. The next poll starts at the contiguous cursor.
                            if (options.Mode == HttpMode.LongPoll)
                                delivery.TrySetResult(true);
                            else
                                delivery.TrySetException(
                                    new InvalidDataException("Downstream sequence gap")
                                );
                            return;
                        }
                        receivedCursor = sequence;
                    }
                    try
                    {
                        target.Receive(batch);
                    }
                    finally
                    {
                        lock (sync)
                            if (!IsClosed && options.Mode != HttpMode.LongPoll)
                                Start();
                        delivery.TrySetResult(true);
                    }
                })
            )
                throw new OperationCanceledException();
            if (await delivery.Task.ConfigureAwait(false))
                return;
        }
    }
}

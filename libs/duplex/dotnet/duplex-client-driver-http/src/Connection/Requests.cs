#nullable enable
using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Client.Driver.Http;

public sealed partial class HttpDriver
{
    private void Start()
    {
        if (posting)
            return;
        posting = true;
        _ = Task.Run(PostAsync);
    }

    private byte[] TakePost()
    {
        if (posts.Count == 0)
            return Array.Empty<byte>();
        var first = posts.Dequeue();
        if (posts.Count == 0 || posts.Peek().Length > options.MaxPostBytes - first.Length)
            return first;
        using var buffer = new MemoryStream();
        buffer.Write(first, 0, first.Length);
        while (posts.Count != 0 && posts.Peek().Length <= options.MaxPostBytes - buffer.Length)
        {
            var next = posts.Dequeue();
            buffer.Write(next, 0, next.Length);
        }
        return buffer.ToArray();
    }

    private async Task PostAsync()
    {
        try
        {
            while (true)
            {
                byte[] body;
                ulong cursor;
                lock (sync)
                {
                    if (
                        IsClosed
                        || (
                            posts.Count == 0
                            && (options.Mode == HttpMode.LongPoll || receivedCursor == ackdCursor)
                        )
                    )
                    {
                        posting = false;
                        return;
                    }
                    body = TakePost();
                    cursor = receivedCursor;
                }
                using var request = CreateRequest(HttpMethod.Post, options.Address, cursor);
                request.Content = new ByteArrayContent(body);
                request.Content.Headers.ContentType = new MediaTypeHeaderValue(Headers.Binary);
                using var response = await SendAsync(request).ConfigureAwait(false);
                if (!CheckStatus(response, false))
                    return;
                var claim = response.Headers.TryGetValues(Headers.Transport, out var values)
                    ? Headers.ParseId(string.Join(",", values))
                    : id;
                if (claim == null || (id != null && id != claim))
                {
                    End(ErrorCode.ConnectionLoss);
                    return;
                }
                if (id == null)
                {
                    id = claim;
                    _ = Task.Run(ReadDownstreamAsync);
                }
                await ReadResponseAsync(response, true).ConfigureAwait(false);
                bool resume;
                lock (sync)
                {
                    if (IsClosed)
                        return;
                    ackdCursor = cursor;
                    queuedBytes -= body.Length;
                    resume = notify && body.Length != 0;
                    if (body.Length != 0)
                        capacityChanged = !resume;
                    if (resume)
                        notify = false;
                }
                if (resume)
                    receiver!.Hub.Post(receiver.ResumeWrites);
            }
        }
        catch (InvalidDataException)
        {
            End(ErrorCode.MalformedMessage, FailureCategory.Framing);
        }
        catch (Exception)
        {
            End(ErrorCode.ConnectionLoss, FailureCategory.Write);
        }
    }

    private HttpRequestMessage CreateRequest(HttpMethod method, Uri address, ulong cursor)
    {
        var request = new HttpRequestMessage(method, address);
        request.Headers.Add(Headers.Received, Headers.FormatCursor(cursor));
        if (id != null)
            request.Headers.Add(Headers.Transport, id);
        request.Headers.CacheControl = new CacheControlHeaderValue { NoStore = true };
        return request;
    }

    private Task<HttpResponseMessage> SendAsync(HttpRequestMessage request) =>
        client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, stop.Token);

    private bool CheckStatus(HttpResponseMessage response, bool reopened)
    {
        var status = response.StatusCode;
        if (status == HttpStatusCode.OK || status == HttpStatusCode.NoContent)
            return true;
        if (
            reopened
            && (status == HttpStatusCode.NotFound || status == HttpStatusCode.ServiceUnavailable)
        )
            End(ErrorCode.ConnectionLoss, eof: true);
        else
            End((int)status == 413 ? ErrorCode.Overload : ErrorCode.ConnectionLoss);
        return false;
    }
}

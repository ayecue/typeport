#nullable enable
using System;
using System.Globalization;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Provider.Driver.Http;

public sealed partial class HttpProvider
{
    public async Task HandleAsync(HttpExchange exchange, CancellationToken cancellation = default)
    {
        if (exchange == null)
            throw new ArgumentNullException(nameof(exchange));
        var preflight = exchange.Method == "OPTIONS";
        SetHeaders(exchange, preflight);
        var post = exchange.Method == "POST";
        var path = exchange.Path;
        if (preflight && (path == options.Path || path == options.DownstreamPath))
        {
            exchange.StatusCode = 204;
            return;
        }
        if (
            !(post && path == options.Path)
            && !(exchange.Method == "GET" && path == options.DownstreamPath)
        )
        {
            exchange.StatusCode = 404;
            return;
        }
        var admitted = false;
        lock (sync)
        {
            if (!closed && requests < options.MaxRequests)
            {
                requests++;
                admitted = true;
            }
        }
        if (!admitted)
        {
            exchange.StatusCode = 503;
            return;
        }
        try
        {
            using var request = CancellationTokenSource.CreateLinkedTokenSource(
                stop.Token,
                cancellation
            );
            await RouteAsync(exchange, post, request.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (!cancellation.IsCancellationRequested)
        {
            if (!exchange.ResponseStarted)
                exchange.StatusCode = 503;
        }
        finally
        {
            lock (sync)
                requests--;
        }
    }

    private async Task RouteAsync(HttpExchange exchange, bool post, CancellationToken token)
    {
        var claim = exchange.GetHeader(Headers.Transport);
        var parsedCursor = Headers.ParseCursor(exchange.GetHeader(Headers.Received));
        var cursor = parsedCursor ?? 0;
        if (post && claim == null && cursor == 0)
        {
            await OpenAsync(exchange, token).ConfigureAwait(false);
            return;
        }
        var id = Headers.ParseId(claim);
        if (id == null)
        {
            exchange.StatusCode = 400;
            return;
        }
        var session = Find(id);
        if (session == null)
        {
            exchange.StatusCode = 404;
            return;
        }
        try
        {
            if (parsedCursor.HasValue && !session.TryAcknowledge(cursor))
            {
                exchange.StatusCode = 400;
                return;
            }
            using var request = CancellationTokenSource.CreateLinkedTokenSource(
                token,
                session.CloseToken
            );
            if (post)
            {
                var body = await ReadBodyAsync(exchange, request.Token).ConfigureAwait(false);
                if (body.HasValue)
                    await PostAsync(exchange, session, body.Value, cursor, false, request.Token)
                        .ConfigureAwait(false);
            }
            else if (options.Mode == HttpMode.LongPoll)
                await PollAsync(exchange, session, cursor, options.PollMilliseconds, request.Token)
                    .ConfigureAwait(false);
            else
                await StreamAsync(exchange, session, cursor, request.Token).ConfigureAwait(false);
        }
        finally
        {
            Release(session);
        }
    }

    private void SetHeaders(HttpExchange exchange, bool preflight)
    {
        exchange.SetHeader("Cache-Control", "no-store, no-transform");
        if (options.AllowOrigin == null)
            return;
        exchange.SetHeader("Access-Control-Allow-Origin", options.AllowOrigin);
        exchange.SetHeader("Access-Control-Expose-Headers", Headers.Transport);
        if (!preflight)
            return;
        exchange.SetHeader("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
        exchange.SetHeader(
            "Access-Control-Allow-Headers",
            $"content-type, {Headers.Transport}, {Headers.Received}"
        );
        if (options.PreflightSeconds.HasValue)
            exchange.SetHeader(
                "Access-Control-Max-Age",
                options.PreflightSeconds.Value.ToString(CultureInfo.InvariantCulture)
            );
    }
}

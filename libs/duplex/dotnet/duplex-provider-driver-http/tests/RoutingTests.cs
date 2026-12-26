using Microsoft.AspNetCore.Builder;
using Microsoft.Extensions.DependencyInjection;
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Provider.Driver.Http;
using Typeport.Duplex.Tests.Support;
using static Typeport.Duplex.Tests.Support.RequestSetup;

namespace Typeport.Duplex.Tests;

public sealed class RoutingTests
{
    [Theory]
    [InlineData("POST", "/duplex", "/duplex", 400)]
    [InlineData("GET", "/duplex", "/duplex/events", 400)]
    [InlineData("OPTIONS", "/duplex", "/duplex/events", 204)]
    [InlineData("OPTIONS", "/other", "/other/duplex/events", 404)]
    public async Task should_match_the_full_path_inside_a_branch(
        string method,
        string branch,
        string path,
        int expected
    )
    {
        using var provider = new HttpProvider(new Hub(), new(HttpMode.Events, 1, 2), _ => { });
        using var services = new ServiceCollection().BuildServiceProvider();
        var app = new ApplicationBuilder(services);
        app.Map(branch, mapped => mapped.Run(provider.HandleAsync));
        var context = CreateRequest(method, path, body: []);
        await app.Build()(context);
        Assert.Equal(expected, context.Response.StatusCode);
    }

    [Theory]
    [InlineData("POST", "/api/", null, "", 400)]
    [InlineData("POST", "/api/", null, "00", 400)]
    [InlineData("POST", "/api/", null, "0201", 400)]
    [InlineData("POST", "/api/", null, "01010201", 400)]
    [InlineData("POST", "/api/", null, "80808080", 400)]
    [InlineData("POST", "/api/", null, "0401020304", 413)]
    [InlineData("GET", "/api/events", "bad", "", 400)]
    [InlineData("GET", "/api/events", "0123456789abcdef0123456789abcdef", "", 404)]
    [InlineData("GET", "/api/", null, "", 404)]
    [InlineData("GET", "/api/stream", null, "", 404)]
    [InlineData("POST", "/api/events", null, "", 404)]
    [InlineData("OPTIONS", "/api/events", null, "", 204)]
    public async Task should_check_route_cors_and_body_before_allocating(
        string method,
        string path,
        string? id,
        string hex,
        int expected
    )
    {
        var opened = 0;
        using var provider = new HttpProvider(
            new Hub(),
            new(
                HttpMode.Events,
                1,
                3,
                path: "/api/",
                maxBodyBytes: 4,
                allowOrigin: "https://example.test"
            ),
            _ => opened++
        );
        var context = CreateRequest(method, path, id, Convert.FromHexString(hex));
        await provider.HandleAsync(context);
        Assert.Equal(expected, context.Response.StatusCode);
        var headers = context.Response.Headers;
        Assert.Equal("https://example.test", headers.AccessControlAllowOrigin.ToString());
        Assert.Equal(Headers.Transport, headers.AccessControlExposeHeaders.ToString());
        Assert.Contains("no-transform", headers.CacheControl.ToString());
        if (method == "OPTIONS")
        {
            Assert.Contains(Headers.Received, headers.AccessControlAllowHeaders.ToString());
            Assert.Contains(Headers.Transport, headers.AccessControlAllowHeaders.ToString());
            Assert.Equal("600", headers.AccessControlMaxAge.ToString());
        }
        Assert.Equal(0, opened);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task should_release_capacity_on_setup_failure_and_cancel_an_open_poll(
        bool disconnect
    )
    {
        var hub = new Hub();
        hub.Start();
        var attempts = 0;
        using var provider = new HttpProvider(
            hub,
            new(HttpMode.LongPoll, 1, 2),
            transport =>
            {
                if (++attempts != 1)
                    return;
                if (disconnect)
                {
                    transport.Disconnect();
                    return;
                }
                transport.OnShutdown += () => throw new ApplicationException("cleanup");
                throw new InvalidOperationException("configuration");
            }
        );
        try
        {
            var failed = CreateRequest("POST");
            await provider.HandleAsync(failed);
            Assert.Equal(503, failed.Response.StatusCode);
            Assert.False(failed.Response.Headers.ContainsKey(Headers.Transport));
            var opened = CreateRequest("POST");
            await provider.HandleAsync(opened);
            Assert.Equal(204, opened.Response.StatusCode);
            var id = opened.Response.Headers[Headers.Transport].ToString();
            Assert.NotNull(Headers.ParseId(id));
            var full = CreateRequest("POST");
            await provider.HandleAsync(full);
            Assert.Equal(503, full.Response.StatusCode);
            var future = CreateRequest("GET", id: id);
            future.Request.Headers[Headers.Received] = "+18446744073709551615";
            await provider.HandleAsync(future);
            Assert.Equal(400, future.Response.StatusCode);
            var poll = CreateRequest("GET", id: id);
            var waiting = provider.HandleAsync(poll);
            Assert.False(waiting.IsCompleted);
            provider.Dispose();
            await waiting.WaitAsync(TimeSpan.FromSeconds(3), TestContext.Current.CancellationToken);
            Assert.Equal(503, poll.Response.StatusCode);
        }
        finally
        {
            await hub.StopAsync(provider.Dispose);
        }
    }

    [Fact]
    public async Task should_expire_idle_sessions_and_stop_accepting_when_the_hub_stops()
    {
        var hub = new Hub();
        hub.Start();
        var ended = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var provider = new HttpProvider(
            hub,
            new(HttpMode.Stream, 1, 2, idleMilliseconds: 50),
            t => t.OnShutdown += () => ended.TrySetResult()
        );
        var initial = CreateRequest("POST");
        await provider.HandleAsync(initial);
        await ended.Task.WaitAsync(TimeSpan.FromSeconds(3), TestContext.Current.CancellationToken);
        var expired = CreateRequest(
            "GET",
            "/duplex/stream",
            initial.Response.Headers[Headers.Transport].ToString()
        );
        await provider.HandleAsync(expired);
        Assert.Equal(404, expired.Response.StatusCode);
        await hub.StopAsync(() => { });
        var refused = CreateRequest("POST");
        await provider.HandleAsync(refused);
        Assert.Equal(503, refused.Response.StatusCode);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task should_flush_the_mode_heartbeat_and_stop_on_request_abort(bool events)
    {
        var mode = events ? HttpMode.Events : HttpMode.Stream;
        var hub = new Hub();
        hub.Start();
        using var provider = new HttpProvider(
            hub,
            new(mode, 1, 2, heartbeatMilliseconds: 10),
            _ => { }
        );
        using var cancel = CancellationTokenSource.CreateLinkedTokenSource(
            TestContext.Current.CancellationToken
        );
        cancel.CancelAfter(TimeSpan.FromSeconds(3));
        try
        {
            var initial = CreateRequest("POST");
            await provider.HandleAsync(initial);
            Assert.Equal(204, initial.Response.StatusCode);
            var id = initial.Response.Headers[Headers.Transport].ToString();
            var get = CreateRequest("GET", "/duplex" + mode.Suffix, id);
            get.RequestAborted = cancel.Token;
            using var output = new HeartbeatStream(cancel);
            get.Response.Body = output;
            await provider.HandleAsync(get);
            Assert.Equal(mode.ContentType, get.Response.ContentType);
            Assert.Equal(
                events ? ": open\n\n: alive\n\n"u8.ToArray() : new byte[] { 0 },
                output.ToArray()
            );
            Assert.Equal(2, output.Flushes);
        }
        finally
        {
            await hub.StopAsync(provider.Dispose);
        }
    }
}

using System.Net.WebSockets;
using Typeport.Duplex.Client.Driver.WebSocket;
using Typeport.Duplex.IO.WebSocket;

namespace Typeport.Duplex.Client.Driver.WebSocket.Tests;

public sealed class WebSocketClientOptionsTests
{
    [Fact]
    public void should_create_default_limits_when_none_supplied()
    {
        var first = new WebSocketClientOptions();
        var second = new WebSocketClientOptions();

        Assert.NotNull(first.Limits);
        Assert.NotSame(first.Limits, second.Limits);
        Assert.Equal(WebSocketLimits.DefaultBytes, first.Limits.MaxBatchBytes);
        Assert.Equal(WebSocketLimits.DefaultBytes, first.Limits.MaxPendingBytes);
        Assert.Null(first.Configure);
    }

    [Fact]
    public void should_retain_supplied_limits_instance()
    {
        var limits = new WebSocketLimits(128, 256);

        var options = new WebSocketClientOptions(limits);

        Assert.Same(limits, options.Limits);
        Assert.Equal(128, options.Limits.MaxBatchBytes);
        Assert.Equal(256, options.Limits.MaxPendingBytes);
    }

    [Fact]
    public void should_expose_supplied_configure_callback()
    {
        Action<ClientWebSocketOptions> configure = options =>
            options.SetRequestHeader("X-Test", "1");

        var options = new WebSocketClientOptions(configure: configure);

        Assert.Same(configure, options.Configure);
    }
}

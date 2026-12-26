using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Lifetime;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Lifetime;

public class FailureTests
{
    [Theory]
    [MemberData(nameof(FailureSetup.Failures), MemberType = typeof(FailureSetup))]
    public void should_disconnect_after_a_stream_failure(StreamOperation operation, Type errorType)
    {
        var hub = new Hub();
        var error = (Exception)Activator.CreateInstance(errorType)!;
        var stream = new FailingStream(operation, error);
        var security = new RecordingSecurity { Handshake = new byte[10] };
        var driver = new StreamConnection(hub, stream, security);
        var endCount = 0;
        driver.Transport.OnShutdown += () => endCount++;
        driver.Start();
        hub.RunReadyWork();
        if (operation == StreamOperation.Dispose)
            driver.Dispose();

        Assert.True(stream.DisposeStart.Wait(WaitLimit, TestContext.Current.CancellationToken));
        Thread.Sleep(FailureSetup.SettleTime);
        hub.RunReadyWork();

        Assert.Equal(1, endCount);
        Assert.Equal(ErrorCode.ConnectionLoss, driver.Transport.EndReason);
        Assert.Equal(0, driver.QueuedBytes);
    }

    [Theory]
    [InlineData(typeof(IOException))]
    [InlineData(typeof(InvalidOperationException))]
    [InlineData(typeof(TimeoutException))]
    public void should_pass_on_the_exceptions_of_a_subscriber(Type errorType)
    {
        var hub = new Hub();
        var error = (Exception)Activator.CreateInstance(errorType)!;
        var stream = new SuppliedStream([]);
        var driver = new StreamConnection(hub, stream);
        driver.Transport.OnShutdown += () => throw error;
        driver.Start();

        Assert.Same(error, Record.Exception(driver.Abort));
        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }

    [Fact]
    public void should_close_the_stream_if_the_transport_fails()
    {
        var hub = new Hub();
        var error = new InvalidOperationException("setup");
        var stream = new SuppliedStream([]);

        var thrownError = Record.Exception(() =>
            new StreamConnection(hub, stream, new FailingSecurity(error))
        );

        Assert.Same(error, thrownError);
        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }

    [Fact]
    public void should_close_the_client_if_the_transport_fails()
    {
        var hub = new Hub();
        var (client, server) = ConnectSockets();
        using var closing = client;
        var error = new ApplicationException("setup");

        var thrownError = Record.Exception(() =>
            StreamDriver
                .CreateFromTcpClient(server, BothRoles)
                .Prepare(hub, security: new FailingSecurity(error))
        );

        Assert.Same(error, thrownError);
        Assert.Equal(0, client.GetStream().Read(new byte[1]));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_the_stream_if_the_hub_has_stopped(bool isSecure)
    {
        var hub = new Hub();
        hub.Stop();
        var stream = new SuppliedStream([]);
        var security = isSecure ? new RecordSecurity() : null;

        Assert.Throws<InvalidOperationException>(() => new StreamConnection(hub, stream, security));

        Assert.True(SpinWait.SpinUntil(() => stream.IsDisposed, WaitLimit));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_close_the_client_if_its_security_stops_the_hub(bool isInitiator)
    {
        var hub = new Hub();
        var (client, server) = ConnectSockets();
        using var closing = client;
        var security = new RecordSecurity(isInitiator)
        {
            OnCreate = () => Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully),
        };

        Assert.Throws<InvalidOperationException>(() =>
            StreamDriver.CreateFromTcpClient(server, BothRoles).Prepare(hub, security: security)
        );

        Assert.True(IsClosedByServer(client));
    }
}

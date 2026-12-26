using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Vault.Client;

namespace Typeport.Duplex.Tests.Driver;

using Client = Typeport.Duplex.TestSupport.Calculator.Client;

public class PreparationTests : PreparationSetup
{
    [Fact]
    public void should_reject_immediate_start_on_a_reserved_driver()
    {
        using var owner = Transport.Prepare(hub, driver);
        Assert.Throws<InvalidOperationException>(() => new Transport(hub, driver));
        Assert.Equal(0, driver.StartCount);
        Assert.Equal(0, driver.DisposeCount);

        owner.Start();
        Assert.Equal(1, driver.StartCount);
    }

    [Fact]
    public void should_reject_preparation_after_immediate_start()
    {
        var transport = new Transport(hub, driver);
        Assert.Throws<InvalidOperationException>(() => Transport.Prepare(hub, driver));
        Assert.Equal(1, driver.StartCount);
        Assert.Equal(0, driver.DisposeCount);

        driver.Receiver.Disconnect();
        Assert.Equal(ErrorCode.ConnectionLoss, transport.EndReason);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_bind_the_driver_once_after_registration()
    {
        using var owner = Transport.Prepare(hub, driver);
        var channel = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        var acknowledgments = 0;
        channel.OnAck += _ => acknowledgments++;
        driver.OnStart = receiver =>
        {
            Assert.Same(hub, receiver.Hub);
            Assert.Throws<InvalidOperationException>(owner.Start);
            receiver.Receive(FixtureSetup.CreateOpenBatch());
            Assert.Equal(1, acknowledgments);
        };
        Assert.Throws<InvalidOperationException>(() => Transport.Prepare(hub, driver));
        Assert.False(hub.RunReadyWork());
        Assert.Empty(driver.Records);
        Assert.Equal(0, driver.StartCount);

        owner.Start();
        hub.RunReadyWork();

        Assert.Throws<InvalidOperationException>(owner.Start);
        Assert.Equal(1, driver.StartCount);
        var reader = new TestFrames.Reader();
        var frames = reader.Read(Assert.Single(driver.Records)).SelectMany(slice => slice.Frames);
        Assert.StartsWith("Ack(", Assert.Single(frames));
        _ = new Client.UserChannel(owner.Transport, new Client.UserRouter());
        hub.RunReadyWork();
        Assert.Equal(2, driver.Records.Count);
        Assert.StartsWith(
            "Open(",
            Assert.Single(reader.Read(driver.Records[1]).SelectMany(slice => slice.Frames))
        );
    }

    [Fact]
    public void should_gate_the_client_until_the_handshake_completes()
    {
        var security = new RecordSecurity(initiate: true);
        using var owner = Transport.Prepare(hub, driver, security: security);
        var channel = new Client.UserChannel(owner.Transport, new Client.UserRouter());
        var insecure = new AskerChannel(owner.Transport);
        Assert.False(hub.RunReadyWork());
        Assert.Null(insecure.CloseReason);
        Assert.Empty(driver.Records);

        owner.Start();
        hub.RunReadyWork();
        Assert.Equal(ErrorCode.Insecure, insecure.CloseReason);
        Assert.Equal(new byte[] { 1 }, Assert.Single(driver.Records));
        Assert.Equal(0, owner.Transport.Writer.OrderedBytes);
        for (var index = 0; index < 6; index++)
            channel.RunHealthCheck();
        Assert.Null(channel.CloseReason);

        driver.Receiver.Receive([2]);
        hub.RunReadyWork();
        Assert.Equal(3, driver.Records.Count);
        Assert.Equal(new byte[] { 2 }, driver.Records[1]);
        Assert.Equal(0xAA, driver.Records[2][0]);
        Assert.Equal(1, security.SealCount);
    }

    [Fact]
    public void should_keep_the_first_disconnect_and_skip_the_handshake()
    {
        using var owner = Transport.Prepare(
            hub,
            driver,
            MonitorSetup.Options,
            new RecordSecurity(true)
        );
        var transport = owner.Transport;
        var channel = new CalculatorChannel(transport, new CalculatorRouter());
        var shutdowns = 0;
        transport.OnShutdown += () => shutdowns++;
        driver.OnStart = receiver => receiver.Disconnect(ErrorCode.Overload, FailureCategory.Read);
        driver.OnDispose = () => driver.Receiver.Disconnect();

        owner.Start();
        owner.Dispose();
        driver.Receiver.Receive([2]);
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Overload, transport.EndReason);
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        Assert.True(transport.TryGetMetrics(out var metrics));
        Assert.Equal(FailureCategory.Read, metrics.Read().Failure);
        Assert.Empty(driver.Records);
        Assert.Equal(1, driver.DisposeCount);
        Assert.Equal(1, shutdowns);
        Assert.True(transport.Endpoints.IsEmpty);
    }

    [Fact]
    public void should_report_a_synchronous_driver_disconnect_to_new_channels()
    {
        using var owner = Transport.Prepare(hub, driver);
        driver.OnStart = receiver => receiver.Disconnect(ErrorCode.Overload, FailureCategory.Read);
        owner.Start();

        var client = new Client.UserChannel(owner.Transport, new Client.UserRouter());
        var provider = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        var clientCloses = new List<ErrorCode>();
        var providerCloses = new List<ErrorCode>();
        client.OnClose += clientCloses.Add;
        provider.OnClose += providerCloses.Add;
        Assert.Null(client.CloseReason);
        Assert.Null(provider.CloseReason);

        hub.RunReadyWork();
        Assert.Equal([ErrorCode.Overload], clientCloses);
        Assert.Equal([ErrorCode.Overload], providerCloses);
        Assert.True(owner.Transport.Endpoints.IsEmpty);
        Assert.Empty(driver.Records);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_abort_incomplete_configuration_without_starting()
    {
        CalculatorChannel? channel = null;
        var owner = Transport.Prepare(hub, driver);
        Assert.Throws<InvalidOperationException>(() =>
        {
            using (owner)
            {
                channel = new CalculatorChannel(owner.Transport, new CalculatorRouter());
                _ = new CalculatorChannel(owner.Transport, new CalculatorRouter());
            }
        });
        Assert.Equal(ErrorCode.ClosedChannel, channel!.CloseReason);
        Assert.True(owner.Transport.Endpoints.IsEmpty);
        Assert.Throws<InvalidOperationException>(owner.Start);
        Assert.Throws<ChannelException>(() =>
            new CalculatorChannel(owner.Transport, new CalculatorRouter())
        );
        Assert.Equal(0, driver.StartCount);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_release_a_claimed_driver_if_configuration_reenters_and_fails()
    {
        var error = new IOException("factory");
        var security = new RecordSecurity
        {
            OnCreate = () =>
            {
                Assert.Throws<InvalidOperationException>(() => Transport.Prepare(hub, driver));
                Assert.Equal(0, driver.DisposeCount);
                throw error;
            },
        };
        driver.OnDispose = () => throw new ApplicationException();
        Assert.Same(
            error,
            Record.Exception(() => Transport.Prepare(hub, driver, security: security))
        );
        Assert.Equal(0, driver.StartCount);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_start_the_handshake_only_after_driver_start_and_release_on_failure()
    {
        var error = new InvalidOperationException("handshake");
        var started = false;
        var security = new RecordSecurity(true)
        {
            OnHandshake = () =>
            {
                Assert.True(started);
                throw error;
            },
        };
        driver.OnStart = _ => started = true;
        using var owner = Transport.Prepare(hub, driver, MonitorSetup.Options, security);
        var channel = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        Assert.Same(error, Record.Exception(owner.Start));
        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.True(owner.Transport.TryGetMetrics(out var metrics));
        Assert.Equal(FailureCategory.Security, metrics.Read().Failure);
        Assert.Empty(driver.Records);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_keep_a_posted_driver_failure_through_hub_shutdown()
    {
        using var owner = Transport.Prepare(hub, driver, MonitorSetup.Options);
        owner.Start();
        Assert.True(driver.Receiver.PostDisconnect(ErrorCode.Overload, FailureCategory.Framing));
        Assert.True(
            hub.StopAsync(() => Assert.Null(owner.Transport.EndReason)).IsCompletedSuccessfully
        );
        Assert.Equal(ErrorCode.Overload, owner.Transport.EndReason);
        Assert.True(owner.Transport.TryGetMetrics(out var metrics));
        Assert.Equal(FailureCategory.Framing, metrics.Read().Failure);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_preserve_a_synchronous_handler_error_while_releasing_every_channel()
    {
        using var owner = Transport.Prepare(hub, driver);
        var first = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        var other = new Client.UserChannel(owner.Transport, new Client.UserRouter());
        var error = new IOException("callback");
        first.OnAck += _ => throw error;
        first.OnClose += _ => throw new ApplicationException();
        driver.OnStart = receiver => receiver.Receive(FixtureSetup.CreateOpenBatch());
        driver.OnDispose = () => throw new ApplicationException();

        Assert.Same(error, Record.Exception(owner.Start));
        hub.RunReadyWork();

        Assert.True(owner.Transport.Endpoints.IsEmpty);
        Assert.Equal(ErrorCode.ConnectionLoss, first.CloseReason);
        Assert.Equal(ErrorCode.ConnectionLoss, other.CloseReason);
        Assert.Equal(1, driver.DisposeCount);
        Assert.Empty(driver.Records);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_abort_an_idle_connection_when_the_hub_stops(bool started)
    {
        using var owner = Transport.Prepare(hub, driver);
        if (started)
            owner.Start();
        Assert.True(
            hub.StopAsync(() => Assert.Equal(0, driver.DisposeCount)).IsCompletedSuccessfully
        );
        Assert.Equal(1, driver.DisposeCount);
        Assert.Throws<InvalidOperationException>(owner.Start);
    }

    [Fact]
    public void should_wait_for_local_completion_and_marshal_the_receipt_to_the_owner()
    {
        driver.Completion = WriteCompletion.Tracked;
        driver.Result = Submission.Complete;
        using var owner = Transport.Prepare(hub, driver, MonitorSetup.Options);
        var transport = owner.Transport;
        var channel = new CalculatorChannel(transport, new CalculatorRouter());
        var shutdowns = 0;
        transport.OnShutdown += () => shutdowns++;
        owner.Start();
        driver.Receiver.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.Result = Submission.Pending;
        channel.Close();
        driver.Receiver.ResumeWrites();
        hub.RunReadyWork();
        Assert.Equal(0, shutdowns);
        Assert.True(transport.TryGetMetrics(out var metrics));
        Assert.True(metrics.Read().Gauges!.Value.IsSubmissionPending);

        var sequence = driver.Sequences[^1];
        var worker = new Thread(() => driver.Receiver.CompleteWrite(sequence));
        worker.Start();
        Assert.True(worker.Join(TimeSpan.FromSeconds(5)));
        Assert.True(metrics.Read().Gauges!.Value.IsSubmissionPending);
        hub.RunReadyWork();

        Assert.False(metrics.Read().Gauges!.Value.IsSubmissionPending);
        Assert.Equal(1, shutdowns);
    }
}

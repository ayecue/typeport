using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests;

public class StdioTests
{
    [Fact]
    public void should_connect_both_roles_over_separate_pipes()
    {
        var hub = new Hub();
        var (input, peerOutput) = CreatePipe();
        var (peerInput, output) = CreatePipe();
        using var client = new StreamConnection(
            hub,
            StreamDriver.CreateFromStdio(input, output, DriverRoles.Client)
        );
        using var provider = new StreamConnection(
            hub,
            StreamDriver.CreateFromStdio(peerInput, peerOutput, DriverRoles.Provider)
        );
        Assert.Equal("stdio", client.Driver.Name);
        var logger = new FixtureSetup.Logger([]);
        var calculator = new CalculatorChannel(provider.Transport, logger);
        var user = new UserChannel(client.Transport, new UserRouter());
        provider.Start();
        client.Start();
        RunUntil(hub, () => user.Connection != null && calculator.Connection != null);

        ErrorCode? reason = null;
        calculator.OnEnd += code => reason = code;
        user.Close();
        RunUntil(hub, () => reason != null);

        Assert.Equal(ErrorCode.ClosedChannel, reason);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_finish_the_submitted_record_after_the_input_or_driver_ends(bool isDisposed)
    {
        var hub = new Hub();
        var input = new SuppliedStream([]);
        var output = new BlockedStream();
        output.DisposeRelease.Set();
        var receiver = new RecordingReceiver(hub);
        var driver = StreamDriver.CreateFromStdio(input, output, BothRoles);
        driver.Start(receiver);
        driver.Submit(new byte[10], 1);
        Assert.True(output.WriteStart.Wait(WaitLimit, TestContext.Current.CancellationToken));

        if (isDisposed)
            driver.Dispose();
        else
            input.End();
        RunUntil(hub, () => !receiver.Events.IsEmpty);

        Assert.Equal([isDisposed ? "disconnect" : "end"], receiver.Events);
        Assert.Equal(10, driver.QueuedBytes);
        Assert.False(output.DisposeStart.IsSet);
        output.WriteRelease.Release();
        Assert.True(output.DisposeStart.Wait(WaitLimit, TestContext.Current.CancellationToken));
        Assert.True(SpinWait.SpinUntil(() => input.IsDisposed, WaitLimit));
        Assert.Equal(0, driver.QueuedBytes);
    }

    [Fact]
    public void should_close_the_input_while_the_output_blocks()
    {
        var hub = new Hub();
        var input = new SuppliedStream([]);
        var output = new BlockedStream();
        var driver = StreamDriver.CreateFromStdio(input, output, BothRoles);
        driver.Start(new RecordingReceiver(hub));
        driver.Submit(new byte[10], 1);
        Assert.True(output.WriteStart.Wait(WaitLimit, TestContext.Current.CancellationToken));

        driver.Abort();

        Assert.True(SpinWait.SpinUntil(() => input.IsDisposed, WaitLimit));
        output.WriteRelease.Release();
        output.DisposeRelease.Set();
    }

    [Fact]
    public void should_require_two_streams()
    {
        using var stream = new SuppliedStream([]);

        Assert.Throws<ArgumentException>(() =>
            StreamDriver.CreateFromStdio(stream, stream, BothRoles)
        );

        Assert.False(stream.IsDisposed);
    }
}

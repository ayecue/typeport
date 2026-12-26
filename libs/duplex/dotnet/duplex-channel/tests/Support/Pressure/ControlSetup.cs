using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests.Pressure;

public abstract class ControlSetup
{
    private protected const long Full = 1 << 24;
    private protected readonly ControlledDriver driver = new();
    private readonly TestFrames.Reader reader = new();
    private protected readonly Transport transport;
    private protected readonly CalculatorChannel calculator;
    private protected long now;

    private protected ControlSetup()
    {
        transport = new Transport(new Hub(() => now), driver);
        calculator = new CalculatorChannel(
            transport,
            new Handlers(),
            new ChannelOptions { HealthCheck = new HealthCheck(100, 2, 3) }
        );
        var tracker = new TrackerChannel(
            transport,
            new TrackerRouter(),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        transport.Hub.RunReadyWork();
        transport.Receive(FixtureSetup.CreateOpenBatch());
        transport.Receive(FixtureSetup.CreateOpenBatch(Tracking.Definition));
        ReadFrames();
        driver.QueuedBytes = Full;
        transport.Receive(
            TestFrames.Encode(
                Tracking.Definition.ChannelId,
                Role.Client,
                tracker.Connection!.Value,
                (_, encoder) => encoder.WriteEncodedMessage(100, 40, [])
            )
        );
        Assert.Equal(1, driver.NotificationRequests);
        driver.QueuedBytes = 0;
    }

    private protected void Receive(Control control) =>
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                control.Kind == FrameKind.Open ? 0 : calculator.Connection!.Value,
                (_, encoder) => encoder.WriteControl(control)
            )
        );

    private protected void CheckControl(string prefix)
    {
        Assert.StartsWith(prefix, Assert.Single(ReadFrames()));
        Assert.True(transport.Writer.IsWaitingForCapacity);
        CheckRejection();
    }

    private protected void CheckRejection()
    {
        transport.ResumeWrites();
        Assert.StartsWith("Failure(id 40,", Assert.Single(ReadFrames()));
        Assert.False(transport.Writer.IsWaitingForCapacity);
        Assert.Equal(1, driver.NotificationRequests);
    }

    private protected string[] ReadFrames()
    {
        transport.Hub.RunReadyWork();
        var frames = driver
            .SentBatches.SelectMany(reader.Read)
            .SelectMany(slice => slice.Frames)
            .ToArray();
        driver.SentBatches.Clear();
        return frames;
    }
}

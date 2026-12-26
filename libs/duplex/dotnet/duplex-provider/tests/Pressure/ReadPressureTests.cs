using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Sensor.Provider;

namespace Typeport.Duplex.Tests.Pressure;

public class ReadPressureTests : ReadPressureSetup
{
    [Fact]
    public void should_keep_reading_while_a_fragment_holds_the_messages_back()
    {
        var names = new List<string>();
        var transport = new Transport(hub, driver);
        _ = new CalculatorChannel(
            transport,
            new FragmentSetup.LogRecorder(names),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        _ = new StationChannel(
            transport,
            new FragmentSetup.SilenceRecorder(names),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Calculation.Definition);
        FragmentSetup.Open(transport, Sensor.Definition);
        hub.RunReadyWork();
        var frame = FragmentSetup.EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log("fragmented"))
            )
        );

        transport.Receive(FragmentSetup.EncodeFragment(frame, 0, 5));
        transport.Receive(SensorSetup.EncodeSilences(4097));
        hub.RunReadyWork();
        Assert.Empty(names);
        Assert.Empty(driver.Events);

        transport.Receive(FragmentSetup.EncodeFragment(frame, 5, frame.Length));
        Assert.Equal("pause", driver.Events[0]);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
        Assert.Equal(4098, names.Count);
        Assert.Equal("log", names[0]);
    }

    [Fact]
    public void should_dispatch_input_received_while_resuming()
    {
        var names = new List<string>();
        var transport = SensorSetup.OpenSensor(hub, driver, names);
        driver.OnResume = () =>
        {
            driver.OnResume = null;
            transport.Receive(SensorSetup.EncodeSilences(3));
        };

        transport.Receive(SensorSetup.EncodeSilences(5000));
        hub.RunReadyWork();

        Assert.Equal(5003, names.Count);
        Assert.Equal(["pause", "resume"], driver.Events);
    }

    [Fact]
    public void should_resume_reading_when_the_transport_ends()
    {
        var names = new List<string>();
        var transport = SensorSetup.OpenSensor(hub, driver, names);
        hub.Post(() =>
        {
            transport.Receive(SensorSetup.EncodeSilences(5000));
            transport.Disconnect();
        });

        hub.RunReadyWork();

        Assert.True(names.Count < 5000);
        Assert.Equal(["pause", "resume"], driver.Events);
    }

    [Fact]
    public void should_close_the_channels_if_the_driver_fails_to_resume_at_the_end()
    {
        var failure = new ApplicationException();
        var transport = SensorSetup.OpenSensor(hub, driver, []);
        driver.OnResume = () => throw failure;
        hub.Post(() =>
        {
            transport.Receive(SensorSetup.EncodeSilences(5000));
            transport.Disconnect();
        });

        Assert.Same(failure, Record.Exception(() => hub.RunReadyWork()));

        Assert.True(transport.Endpoints.IsEmpty);
    }
}

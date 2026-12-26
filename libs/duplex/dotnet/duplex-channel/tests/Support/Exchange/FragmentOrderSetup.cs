using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Exchange;

public abstract class FragmentOrderSetup
{
    private protected readonly Hub hub = new(() => 0);
    private protected readonly Handlers handlers = new();

    private protected CalculatorChannel Open(Transport transport)
    {
        var channel = new CalculatorChannel(
            transport,
            handlers,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        Assert.Equal(FragmentSetup.Connection, channel.Connection);
        return channel;
    }

    private protected static byte[] EncodeLogs(int count, string text) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            FragmentSetup.Connection,
            (_, encoder) =>
            {
                var message = new Log(text);
                for (var index = 0; index < count; index++)
                    encoder.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, message)
                    );
            }
        );
}

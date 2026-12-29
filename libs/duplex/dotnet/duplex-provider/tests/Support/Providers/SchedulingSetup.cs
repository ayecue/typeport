using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public abstract class SchedulingSetup
{
    private protected const int MaxMessagesPerCycle = 1024;
    private protected const int MaxMessagesPerTurn = 16;

    private protected readonly List<string> handledTexts = [];
    private protected readonly Hub hub;
    private protected long now;

    private protected SchedulingSetup() => hub = TransportSetup.CreateHub(() => now);

    private protected Transport Connect(long millisecondsPerMessage = 0) =>
        Connect(new MemoryDriver(), millisecondsPerMessage);

    private protected Transport Connect(MemoryDriver driver, long millisecondsPerMessage) =>
        Connect(
            new LogHandler(text =>
            {
                handledTexts.Add(text);
                now += millisecondsPerMessage;
            }),
            driver
        );

    private protected Transport Connect(CalculatorRouter router, MemoryDriver? driver = null)
    {
        var transport = new Transport(hub, driver ?? new MemoryDriver());
        _ = new CalculatorChannel(
            transport,
            router,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        Open(transport, Calculation.Definition);
        hub.RunReadyWork();
        return transport;
    }

    private protected static byte[] EncodeLogs(params string[] texts) =>
        Encode(encoder =>
        {
            foreach (var text in texts)
            {
                WriteLog(encoder, text);
            }
        });

    private protected static byte[] Encode(Action<FrameEncoder> write) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            Connection,
            (_, encoder) => write(encoder)
        );

    private protected static void WriteLog(FrameEncoder encoder, string text) =>
        encoder.WriteMessage(
            Log.MessageType.Id,
            null,
            writer => LogCodec.Write(writer, new Log(text))
        );
}

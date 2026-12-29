using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Pressure;

internal sealed class DeadlineSetup
{
    internal readonly Hub hub;
    internal readonly Handlers handlers = new();
    internal readonly MeasuredDriver driver = new();
    internal readonly Transport transport;
    internal long timestamp;

    internal DeadlineSetup()
    {
        hub = new Hub(() => 0, () => timestamp);
        transport = new Transport(hub, driver);
        _ = new CalculatorChannel(
            transport,
            handlers,
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        FragmentSetup.Open(transport, Calculation.Definition);
        hub.RunReadyWork();
    }

    internal static byte[] EncodeRequest(params string[] logs) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            FragmentSetup.Connection,
            (_, encoder) =>
            {
                encoder.WriteMessage(
                    Add.MessageType.Id,
                    0,
                    writer => AddCodec.Write(writer, new Add(2, 3))
                );
                foreach (var text in logs)
                    encoder.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log(text))
                    );
            }
        );

    internal sealed class MeasuredDriver : TestDriver, IQueuedBytes
    {
        public override string Name => "measured";

        public Action? OnMeasure { get; set; }

        public long QueuedBytes
        {
            get
            {
                OnMeasure?.Invoke();
                return 0;
            }
        }
    }
}

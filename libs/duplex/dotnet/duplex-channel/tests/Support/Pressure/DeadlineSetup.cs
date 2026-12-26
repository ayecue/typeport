using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Pressure;

public abstract class DeadlineSetup
{
    private protected readonly Hub hub;
    private protected readonly Handlers handlers = new();
    private protected readonly MeasuredDriver driver = new();
    private protected readonly Transport transport;
    private protected long timestamp;

    private protected DeadlineSetup()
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

    private protected static byte[] EncodeRequest(params string[] logs) =>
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

    private protected sealed class MeasuredDriver : TestDriver, IQueuingDriver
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

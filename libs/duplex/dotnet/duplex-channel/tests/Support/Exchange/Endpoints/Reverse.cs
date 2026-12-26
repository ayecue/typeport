using Typeport.Duplex.TestSupport.Calculator.Client;
using Result = Typeport.Duplex.CallResult<
    ulong,
    Typeport.Duplex.TestSupport.Calculator.Client.DivisionFailure
>;

namespace Typeport.Duplex.Tests.Exchange;

// The calculator fixture declares each stream direction separately. Combine its
// payload descriptors to exercise a provider-initiated bidirectional stream.
internal sealed class Reverse : Message
{
    private static readonly MessageType Descriptor = new(
        "Reverse",
        0,
        0,
        Role.Provider,
        65536,
        new ExchangeType(
            1000,
            Sum.MessageType.Exchange!.RequestStream,
            new StreamType(
                CountCodec.ResponseStartPayload,
                CountCodec.ResponseItemPayload,
                CountCodec.ResponseEndPayload,
                2,
                null,
                5
            ),
            null,
            DivideCodec.FailurePayload
        )
    );

    private static readonly ProtocolDefinition Protocol = new(
        "Reverse",
        123,
        Calculation.Definition.Version,
        Calculation.Definition.Core,
        Calculation.Definition.Versions.ToArray(),
        [
            [Descriptor],
            [],
        ],
        null,
        [],
        requiredCapabilities: Capabilities.Persistent
    );

    private static readonly ProtocolBinding Binding = new(
        Protocol,
        [
            new MessageOperations<Reverse>(
                Descriptor,
                (_, _) => { },
                _ => new Reverse(),
                _ => new Reverse(),
                ExchangeOperations.Create<long, Unit, Phase, uint, ulong, DivisionFailure>(
                    Descriptor.Exchange!
                )
            ),
        ],
        [
            SumCodec.MessageItemOperations,
            CountCodec.ResponseStartOperations,
            CountCodec.ResponseItemOperations,
            CountCodec.ResponseEndOperations,
            DivideCodec.FailureOperations,
        ]
    );

    public override MessageType GetMessageType() => Descriptor;

    internal sealed class Provider(Transport transport)
        : ProviderChannel(transport, Binding, Router.None, null)
    {
        public IDuplexCall<long, Unit, Phase, uint, Result> Start(CancellationToken token) =>
            StartDuplex<long, Unit, Phase, uint, Result>(new Reverse(), token);
    }

    internal sealed class Client(Transport transport)
        : ClientChannel(transport, Binding, new Handler(), null, null);

    private sealed class Handler : Router
    {
        public override void Notify(Message message) => throw new InvalidOperationException();

        public override async ValueTask<object?> DispatchAsync(
            Message message,
            IInboundRequest request
        )
        {
            var input = request.GetReader<long, Unit>();
            var output = request.GetWriter<Phase, uint>();
            await output.StartAsync(Phase.Active).ConfigureAwait(false);
            while (await input.ReadAsync().ConfigureAwait(false) is { HasValue: true } item)
                await output.WriteAsync((uint)item.Value).ConfigureAwait(false);
            return Result.Fail(DivisionFailure.ByZero);
        }
    }
}

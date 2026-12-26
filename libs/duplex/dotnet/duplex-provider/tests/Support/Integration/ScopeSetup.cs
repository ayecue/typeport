using Typeport.Duplex.Integration;
using Typeport.Duplex.Provider.Strategy.Batch;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Integration;

public abstract class ScopeSetup : TransportSetup
{
    private static readonly ProtocolDefinition Protocol = Calculation.Definition;
    private protected readonly byte[] open = FixtureSetup.CreateOpenBatch();
    private protected readonly RefusalDetails refusal = new(
        ErrorCode.Busy,
        Protocol.Core,
        Protocol.Version,
        Protocol.Version.Major
    );

    private protected EndpointHandle Register(EndpointEvents events)
    {
        var handle = EndpointRegistration.Register(
            transport,
            Calculation.Binding,
            Role.Provider,
            Router.None,
            new ChannelOptions { WithoutHealthCheck = true },
            events,
            new ProviderBatchPolicy(Protocol)
        );
        hub.RunReadyWork();
        return handle;
    }

    private protected static HandshakeMessage PrepareAck(DecisionAttempt attempt) =>
        attempt.PrepareAck(
            EndpointRegistration.CoreVersion,
            Protocol.Version,
            Protocol.GetVersion(Protocol.Version.Minor)!.Fingerprint,
            null,
            null
        );
}

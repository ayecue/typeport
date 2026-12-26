using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using Typeport.Duplex.TestSupport.Vault.Provider;
using static Typeport.Duplex.Security.Tests.Support.SecuritySetup;

namespace Typeport.Duplex.Security.Tests.Support;

public abstract class SecureTransportSetup
{
    private protected const string Secret = "a secret";

    private protected readonly Hub hub = new();
    private protected readonly MemoryDriver driver = new();

    private protected ErrorCode? OpenVault(NoiseSecurity? security, ProtocolDefinition protocol)
    {
        using var owner = Transport.Prepare(hub, new MemoryDriver(), security: security);
        var channel = new VaultChannel(owner.Transport, protocol);
        owner.Start();
        hub.RunReadyWork();
        return channel.CloseReason;
    }

    private protected static ProtocolDefinition CopyVault(bool? requiresSignedBatches) =>
        new(
            Vault.Definition.Channel,
            Vault.Definition.ChannelId,
            Vault.Definition.Version,
            Vault.Definition.Core,
            Vault.Definition.Versions.ToArray(),
            Vault.Definition.Messages.ToArray(),
            Vault.Definition.Security,
            [],
            requiresSignedBatches: requiresSignedBatches
        );

    private protected static CalculatorChannel CreateChannel(
        Transport transport,
        CalculatorRouter router
    ) => new(transport, router, new ChannelOptions { WithoutHealthCheck = true });

    private protected ISecureSession Connect(NoiseSecurity security)
    {
        var client = security.CreateSession(Core);
        driver.Receiver.Receive(client.StartHandshake()!);
        var second = Assert.Single(driver.SentBatches);
        driver.SentBatches.Clear();
        driver.Receiver.Receive(Receive(client, second));
        hub.RunReadyWork();
        return client;
    }

    private protected static byte[] CreateLogBatch(CalculatorChannel channel) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            channel.Connection!.Value,
            (_, encoder) =>
                encoder.WriteMessage(
                    Log.MessageType.Id,
                    null,
                    writer => LogCodec.Write(writer, new Log(Secret))
                )
        );

    private protected sealed class Tracker : TrackerRouter { }

    private sealed class VaultChannel(Transport transport, ProtocolDefinition protocol)
        : ProviderChannel(
            transport,
            FixtureSetup.CopyBinding(protocol, Vault.Binding),
            Router.None,
            null
        );
}

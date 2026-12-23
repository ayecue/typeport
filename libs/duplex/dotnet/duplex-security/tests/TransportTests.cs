using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using Typeport.Duplex.TestSupport.Vault;
using static Typeport.Duplex.Security.Tests.Support.SecuritySetup;

namespace Typeport.Duplex.Security.Tests;

public class TransportTests
{
    private const string Secret = "a secret";

    private readonly Hub hub = new();
    private readonly MemoryDriver driver = new();

    [Fact]
    public void Should_queue_batches_until_the_handshake_completes()
    {
        var transport = new Transport(hub, driver, CreateProvider());
        var logTexts = new List<string>();
        var channel = CreateChannel(transport, new FixtureSetup.Logger(logTexts));
        channel.Send(FixtureSetup.CreateProgress(new(Secret)));
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);

        var client = Connect(transport, CreateClient());
        transport.Receive(client.Seal(FixtureSetup.CreateOpenBatch()));
        hub.RunReadyWork();
        transport.Receive(client.Seal(CreateLogBatch(channel)));
        hub.RunReadyWork();

        Assert.NotNull(channel.Connection);
        Assert.Equal([Secret], logTexts);
        var secret = TestFrames.ToHex(System.Text.Encoding.UTF8.GetBytes(Secret));
        Assert.All(
            driver.SentBatches,
            batch => Assert.DoesNotContain(secret, TestFrames.ToHex(batch))
        );
        var receivedBatches = driver.SentBatches.Select(batch => Receive(client, batch));
        Assert.Contains(receivedBatches, batch => TestFrames.ToHex(batch).Contains(secret));
    }

    [Fact]
    public void Should_start_the_handshake_as_the_initiator()
    {
        var transport = new Transport(hub, driver, UseZeroFixtureKeys(CreateClient(true)));
        CreateChannel(transport, new FixtureSetup.Logger([]));

        hub.RunReadyWork();

        Assert.Equal([LoadFixture("secureFirst")], driver.SentBatches);
    }

    [Fact]
    public void Should_close_as_insecure_on_a_forged_batch()
    {
        var transport = new Transport(hub, driver, CreateProvider());
        var channel = CreateChannel(transport, new FixtureSetup.Logger([]));
        var client = Connect(transport, CreateClient());

        transport.Receive(Tamper(client.Seal(FixtureSetup.CreateOpenBatch()), 5));
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.Null(channel.Connection);
    }

    [Fact]
    public void Should_close_as_insecure_on_an_untrusted_identity()
    {
        var transport = new Transport(hub, driver, CreateProvider());
        var channel = CreateChannel(transport, new FixtureSetup.Logger([]));

        Connect(transport, new NoiseSecurity(SecurityRole.Initiator, CreateIdentity(3)));

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
    }

    [Fact]
    public void Should_serve_a_protocol_only_over_the_security_it_requires()
    {
        var authenticated = CreateProvider();
        var encrypted = new NoiseSecurity(SecurityRole.Responder, ProviderIdentity);

        Assert.Null(OpenVault(authenticated, Vault.Definition));
        Assert.Equal(ErrorCode.Insecure, OpenVault(encrypted, Vault.Definition));
        Assert.Equal(ErrorCode.Insecure, OpenVault(null, Vault.Definition));
    }

    [Fact]
    public void Should_require_signed_batches_of_a_protocol_that_declares_them()
    {
        Assert.Null(OpenVault(CreateProvider(true), CopyVault(true)));
        Assert.Equal(ErrorCode.Insecure, OpenVault(CreateProvider(), CopyVault(true)));
        Assert.Equal(ErrorCode.Insecure, OpenVault(CreateProvider(true), CopyVault(null)));
    }

    private ErrorCode? OpenVault(NoiseSecurity? security, ProtocolDefinition protocol)
    {
        var channel = new VaultChannel(new Transport(hub, driver, security), protocol);
        hub.RunReadyWork();
        return channel.CloseReason;
    }

    private static ProtocolDefinition CopyVault(bool? requiresSignedBatches) =>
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

    private static CalculatorChannel CreateChannel(Transport transport, CalculatorRouter router) =>
        new(transport, router, new ChannelOptions { WithoutHealthCheck = true });

    private ISecureSession Connect(Transport transport, NoiseSecurity security)
    {
        var client = security.CreateSession(Core);
        transport.Receive(client.StartHandshake()!);
        var second = Assert.Single(driver.SentBatches);
        driver.SentBatches.Clear();
        transport.Receive(Receive(client, second));
        hub.RunReadyWork();
        return client;
    }

    private static byte[] CreateLogBatch(CalculatorChannel channel) =>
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

    private sealed class VaultChannel(Transport transport, ProtocolDefinition protocol)
        : ProviderChannel(transport, protocol, Router.None, null);
}

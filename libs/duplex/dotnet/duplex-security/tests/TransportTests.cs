using Typeport.Duplex.Provider.Strategy.Snapshot;
using Typeport.Duplex.Security.Tests.Support;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using Typeport.Duplex.TestSupport.Tracking.Provider;
using Typeport.Duplex.TestSupport.Vault.Provider;
using static Typeport.Duplex.Security.Tests.Support.SecuritySetup;

namespace Typeport.Duplex.Security.Tests;

public class TransportTests : SecureTransportSetup
{
    [Fact]
    public void should_queue_batches_until_the_handshake_completes()
    {
        using var owner = Transport.Prepare(hub, driver, security: CreateProvider());
        var logTexts = new List<string>();
        var channel = CreateChannel(owner.Transport, new FixtureSetup.Logger(logTexts));
        owner.Start();
        channel.Send(FixtureSetup.CreateProgress(new(Secret)));
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);

        var client = Connect(CreateClient());
        driver.Receiver.Receive(client.Seal(FixtureSetup.CreateOpenBatch()));
        hub.RunReadyWork();
        driver.Receiver.Receive(client.Seal(CreateLogBatch(channel)));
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
    public void should_schedule_snapshots_on_a_shared_encrypted_transport()
    {
        using var owner = Transport.Prepare(hub, driver, security: CreateProvider());
        var transport = owner.Transport;
        var calculator = CreateChannel(transport, new FixtureSetup.Logger([]));
        var tracker = new TrackerChannel(
            transport,
            new Tracker(),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        owner.Start();
        var client = Connect(CreateClient());
        driver.Receiver.Receive(client.Seal(FixtureSetup.CreateOpenBatch()));
        driver.Receiver.Receive(client.Seal(FixtureSetup.CreateOpenBatch(Tracking.Definition)));
        hub.RunReadyWork();
        var limits = new SnapshotLimits(4, 240, 60);
        var snapshots = transport.RegisterStrategy(new SnapshotStrategy(limits));
        var binding = ProviderSnapshotBinder.Bind<Status>(
            tracker,
            Status.MessageType,
            new SnapshotOptions(limits, 10_000)
        );
        tracker.Send(new Notice("initial"));
        for (uint key = 0; key < 4; key++)
            binding.Submit(new Status("update", key));
        binding.Flush();
        for (var i = 0; i < 8; i++)
        {
            tracker.Send(new Notice("event"));
            calculator.Send(FixtureSetup.CreateProgress(new("other")));
            transport.Writer.Flush();
        }
        Assert.Equal(4, snapshots.GetStats().Committed);
        hub.RunReadyWork();
        var reader = new TestFrames.Reader();
        var messages = driver
            .SentBatches.SelectMany(batch => reader.Read(Receive(client, batch)))
            .SelectMany(slice => slice.Frames)
            .Where(frame => frame.StartsWith("Message("))
            .ToArray();
        Assert.Equal(21, messages.Length);
        for (uint key = 0; key < 4; key++)
        {
            var body = FixtureSetup.EncodeToHex(writer =>
                StatusCodec.Write(writer, new Status("update", key))
            );
            Assert.Single(messages, frame => frame.EndsWith($"body {body})"));
        }
    }

    [Fact]
    public void should_start_the_handshake_as_the_initiator()
    {
        var security = UseZeroFixtureKeys(CreateClient(true));
        using var owner = Transport.Prepare(hub, driver, security: security);
        CreateChannel(owner.Transport, new FixtureSetup.Logger([]));

        owner.Start();
        hub.RunReadyWork();

        Assert.Equal([LoadFixture("secureFirst")], driver.SentBatches);
    }

    [Fact]
    public void should_close_as_insecure_on_a_forged_batch()
    {
        using var owner = Transport.Prepare(hub, driver, security: CreateProvider());
        var channel = CreateChannel(owner.Transport, new FixtureSetup.Logger([]));
        owner.Start();
        var client = Connect(CreateClient());

        driver.Receiver.Receive(Tamper(client.Seal(FixtureSetup.CreateOpenBatch()), 5));
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.Null(channel.Connection);
    }

    [Fact]
    public void should_report_an_older_provider_core_when_the_handshake_fails()
    {
        var security = UseZeroFixtureKeys(CreateClient(true));
        using var owner = Transport.Prepare(hub, driver, security: security);
        var channel = new UserChannel(
            owner.Transport,
            new UserRouter(),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        owner.Start();
        hub.RunReadyWork();
        driver.SentBatches.Clear();

        driver.Receiver.Receive(LoadFixture("core1SecureSecond"));
        hub.RunReadyWork();

        Assert.Equal(ErrorCode.VersionMismatch, channel.CloseReason);
        Assert.Equal(VersionSubject.Core, channel.VersionRefusal!.Subject);
        Assert.Equal(VersionConflict.OlderProvider, channel.VersionRefusal.Conflict);
        Assert.Equal(new VersionNumber(1, 0), channel.VersionRefusal.Provider);
        Assert.True(channel.VersionRefusal.IsProviderUpdate);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_close_as_insecure_on_a_malformed_handshake()
    {
        using var owner = Transport.Prepare(hub, driver, security: CreateClient());
        owner.Start();
        hub.RunReadyWork();

        driver.Receiver.Receive(new byte[8]);

        Assert.Equal(ErrorCode.Insecure, owner.Transport.EndReason);
    }

    [Fact]
    public void should_close_as_insecure_on_an_untrusted_identity()
    {
        using var owner = Transport.Prepare(hub, driver, security: CreateProvider());
        var channel = CreateChannel(owner.Transport, new FixtureSetup.Logger([]));
        owner.Start();

        Connect(new NoiseSecurity(SecurityRole.Initiator, CreateIdentity(3)));

        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
    }

    [Fact]
    public void should_serve_a_protocol_only_over_the_security_it_requires()
    {
        var authenticated = CreateProvider();
        var encrypted = new NoiseSecurity(SecurityRole.Responder, ProviderIdentity);

        Assert.Null(OpenVault(authenticated, Vault.Definition));
        Assert.Equal(ErrorCode.Insecure, OpenVault(encrypted, Vault.Definition));
        Assert.Equal(ErrorCode.Insecure, OpenVault(null, Vault.Definition));
    }

    [Fact]
    public void should_require_signed_batches_of_a_protocol_that_declares_them()
    {
        Assert.Null(OpenVault(CreateProvider(true), CopyVault(true)));
        Assert.Equal(ErrorCode.Insecure, OpenVault(CreateProvider(), CopyVault(true)));
        Assert.Equal(ErrorCode.Insecure, OpenVault(CreateProvider(true), CopyVault(null)));
    }
}

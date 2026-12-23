using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Security.Tests.Support.SecuritySetup;

namespace Typeport.Duplex.Security.Tests;

public class SecureSessionTests
{
    [Fact]
    public void Should_match_the_security_fixtures_of_the_other_cores()
    {
        var client = UseZeroFixtureKeys(CreateClient(true)).CreateSession(Core);
        var provider = UseZeroFixtureKeys(CreateProvider(true)).CreateSession(Core);

        var first = client.StartHandshake()!;
        var second = Receive(provider, first);
        var third = Receive(client, second);
        Receive(provider, third);
        var clientBatch = Receive(provider, LoadFixture("secureClientBatch"));
        var providerBatch = Receive(client, LoadFixture("secureProviderBatch"));

        Assert.Equal(LoadFixture("secureFirst"), first);
        Assert.Equal(LoadFixture("secureSecond"), second);
        Assert.Equal(LoadFixture("secureThird"), third);
        Assert.Equal(LoadFixture("secureClientBatch"), client.Seal(clientBatch));
        Assert.Equal(LoadFixture("secureProviderBatch"), provider.Seal(providerBatch));
    }

    [Theory]
    [InlineData(1, false)]
    [InlineData(1, true)]
    [InlineData(100_000, false)]
    [InlineData(100_000, true)]
    public void Should_exchange_batches_in_both_directions(int length, bool signsBatches)
    {
        var (client, provider) = CompleteHandshake(
            CreateClient(signsBatches),
            CreateProvider(signsBatches)
        );
        var batch = CreateBatch(length);

        for (var count = 0; count < 3; count++)
        {
            Assert.Equal(batch, Receive(provider, client.Seal(batch)));
            Assert.Equal(batch, Receive(client, provider.Seal(batch)));
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void Should_refuse_a_batch_with_a_modified_byte(bool signsBatches)
    {
        var length = CompleteHandshake(CreateClient(signsBatches), CreateProvider(signsBatches))
            .Client.Seal(CreateBatch(3))
            .Length;

        for (var index = 0; index < length; index++)
        {
            var (client, provider) = CompleteHandshake(
                CreateClient(signsBatches),
                CreateProvider(signsBatches)
            );
            var changed = Tamper(client.Seal(CreateBatch(3)), index);

            Assert.False(provider.TryReceive(changed, out var batch, out _), $"byte {index}");
            Assert.Null(batch);
            Assert.False(provider.IsReady);
        }
    }

    [Theory]
    [InlineData("secureFirst")]
    [InlineData("secureSecond")]
    [InlineData("secureThird")]
    public void Should_refuse_a_handshake_with_a_modified_byte(string name)
    {
        var message = LoadFixture(name);

        // The first two bytes mark the batch as part of a handshake.
        for (var index = 2; index < message.Length; index++)
        {
            Assert.False(CompletesHandshake(name, Tamper(message, index)), $"byte {index}");
        }
        for (var length = 2; length < message.Length; length++)
        {
            Assert.False(CompletesHandshake(name, message[..length]), $"length {length}");
        }
        Assert.True(CompletesHandshake(name, message));
    }

    [Fact]
    public void Should_refuse_a_public_key_that_makes_the_shared_secret_predictable()
    {
        var provider = CreateProvider().CreateSession(Core);

        var isTrusted = provider.TryReceive([Core, 0, .. new byte[32]], out _, out var reply);

        Assert.False(isTrusted);
        Assert.Null(reply);
    }

    [Fact]
    public void Should_refuse_a_repeated_batch()
    {
        var (client, provider) = CompleteHandshake(CreateClient(), CreateProvider());
        var sealedBatch = client.Seal(CreateBatch(3));
        Receive(provider, sealedBatch);

        var isTrusted = provider.TryReceive(sealedBatch, out var batch, out _);

        Assert.False(isTrusted);
        Assert.Null(batch);
    }

    [Fact]
    public void Should_ignore_batches_that_arrive_before_the_handshake()
    {
        var provider = CreateProvider().CreateSession(Core);

        var isTrusted = provider.TryReceive(CreateBatch(3), out var batch, out var reply);

        Assert.True(isTrusted);
        Assert.Null(batch);
        Assert.Null(reply);
    }

    [Fact]
    public void Should_refuse_identities_it_does_not_trust()
    {
        var untrusted = new NoiseSecurity(SecurityRole.Initiator, CreateIdentity(3));
        var anonymous = new NoiseSecurity(SecurityRole.Initiator);

        Assert.False(ProviderAccepts(untrusted, CreateProvider()));
        Assert.False(ProviderAccepts(anonymous, CreateProvider()));
        Assert.True(ProviderAccepts(anonymous, new NoiseSecurity(SecurityRole.Responder)));
    }

    [Fact]
    public void Should_refuse_a_peer_that_disagrees_about_signing()
    {
        var provider = CreateProvider(true).CreateSession(Core);
        var client = CreateClient().CreateSession(Core);
        var second = Receive(provider, client.StartHandshake()!);

        Assert.False(client.TryReceive(second, out _, out _));
    }

    [Fact]
    public void Should_validate_its_options()
    {
        Assert.Throws<ArgumentException>(() =>
            new NoiseSecurity(SecurityRole.Responder, signsBatches: true)
        );
        Assert.Throws<ArgumentException>(() =>
            new NoiseSecurity(SecurityRole.Responder, new byte[31])
        );
    }

    /// <summary>A session does not parse the bytes after the header.</summary>
    private static byte[] CreateBatch(int length) =>
        [Core, 1, .. Enumerable.Range(0, length).Select(index => (byte)index)];

    private static bool ProviderAccepts(NoiseSecurity clientSecurity, NoiseSecurity security)
    {
        var client = clientSecurity.CreateSession(Core);
        var provider = security.CreateSession(Core);
        var third = Receive(client, Receive(provider, client.StartHandshake()!));
        return provider.TryReceive(third, out _, out _) && provider.IsReady;
    }

    private static bool CompletesHandshake(string name, byte[] message)
    {
        var client = UseZeroFixtureKeys(CreateClient(true)).CreateSession(Core);
        var provider = UseZeroFixtureKeys(CreateProvider(true)).CreateSession(Core);
        var first = client.StartHandshake()!;
        return provider.TryReceive(name == "secureFirst" ? message : first, out _, out var second)
            && client.TryReceive(name == "secureSecond" ? message : second!, out _, out var third)
            && provider.TryReceive(name == "secureThird" ? message : third!, out _, out _)
            && client.IsReady
            && provider.IsReady;
    }
}

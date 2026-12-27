using static Typeport.Duplex.Tests.Support.DefinitionSetup;

namespace Typeport.Duplex.Tests;

public sealed class ProtocolDefinitionTests
{
    [Fact]
    public void should_return_version_only_below_versions_count()
    {
        var first = new VersionInfo(11, null, false);
        var second = new VersionInfo(22, "note", true);
        var definition = CreateDefinition(
            versions: [first, second],
            messages: [],
            flavours: [new Flavour("tcp", null, 100)]
        );

        Assert.Same(first, definition.GetVersion(0));
        Assert.Same(second, definition.GetVersion(1));
        Assert.Null(definition.GetVersion(2));
        Assert.Null(definition.GetVersion(ushort.MaxValue));

        var empty = CreateDefinition(versions: [], messages: [], flavours: []);
        Assert.Null(empty.GetVersion(0));
        Assert.Empty(empty.Versions);
        Assert.Empty(empty.Flavours);
    }

    [Fact]
    public void should_index_flavours_by_transport_name()
    {
        var tcp = new Flavour("tcp", HealthCheck.Default, 1024, timeout: 50);
        var ws = new Flavour("ws", null, null, withoutHealthCheck: true, streamWindow: 64);

        var definition = CreateDefinition(
            versions: [new VersionInfo(1, null, false)],
            messages: [],
            flavours: [tcp, ws]
        );

        Assert.Equal(2, definition.Flavours.Count);
        Assert.Same(tcp, definition.Flavours["tcp"]);
        Assert.Same(ws, definition.Flavours["ws"]);
        Assert.True(definition.Flavours["ws"].WithoutHealthCheck);
        Assert.False(definition.Flavours["tcp"].WithoutHealthCheck);
        Assert.Throws<KeyNotFoundException>(() => _ = definition.Flavours["missing"]);
    }

    [Fact]
    public void should_throw_for_duplicate_flavour_transport_names()
    {
        Assert.Throws<ArgumentException>(() =>
            CreateDefinition(
                versions: [],
                messages: [],
                flavours: [new Flavour("tcp", null, null), new Flavour("tcp", null, 10)]
            )
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_nullable_requires_signed_batches_value(bool signed)
    {
        var definition = new ProtocolDefinition(
            "Chan",
            77u,
            new VersionNumber(2, 0),
            new VersionNumber(1, 0),
            [],
            [],
            SecurityLevel.Encryption,
            [],
            requiresSignedBatches: signed,
            requiredCapabilities: Capabilities.Persistent
        );

        Assert.Equal(signed, definition.RequiresSignedBatches);
        Assert.Equal("Chan", definition.Channel);
        Assert.Equal(77u, definition.ChannelId);
        Assert.Equal(new VersionNumber(2, 0), definition.Version);
        Assert.Equal(new VersionNumber(1, 0), definition.Core);
        Assert.Equal(SecurityLevel.Encryption, definition.Security);
        Assert.Equal(Capabilities.Persistent, definition.RequiredCapabilities);
        Assert.Null(definition.Handshake);
    }

    [Fact]
    public void should_default_signed_batches_security_and_capabilities_to_null_or_none()
    {
        var definition = CreateDefinition(versions: [], messages: [], flavours: []);

        Assert.Null(definition.RequiresSignedBatches);
        Assert.Null(definition.Security);
        Assert.Equal(Capabilities.None, definition.RequiredCapabilities);
    }

    [Fact]
    public void should_enumerate_payloads_in_handshake_then_row_major_exchange_order()
    {
        var open = new PayloadType<string>("open");
        var refusal = new PayloadType<string>("refusal");
        var unaryEnd = new PayloadType<int>("unaryEnd");
        var failure = new PayloadType<bool>("failure");
        var reqItem = new PayloadType<byte>("reqItem");
        var resStart = new PayloadType<long>("resStart");
        var resItem = new PayloadType<int>("resItem");
        var resEnd = new PayloadType<long>("resEnd");

        var unaryMessage = new MessageType(
            "Unary",
            1,
            0,
            Role.Client,
            100,
            new ExchangeType(null, null, null, unaryEnd, failure)
        );
        var streamMessage = new MessageType(
            "Stream",
            2,
            0,
            Role.Client,
            100,
            new ExchangeType(
                null,
                new StreamType(null, reqItem, null, 0, null, null),
                new StreamType(resStart, resItem, resEnd, 0, null, null),
                null,
                null
            )
        );
        var noteMessage = new MessageType("Plain", 3, 0, Role.Client, 100, null);

        var definition = new ProtocolDefinition(
            "Payloads",
            1,
            new VersionNumber(1, 0),
            new VersionNumber(1, 0),
            [],
            [
                [noteMessage],
                [unaryMessage, streamMessage],
            ],
            null,
            [],
            handshake: new HandshakeType(open, null, refusal)
        );

        Assert.Equal(
            new PayloadType[]
            {
                open,
                refusal,
                unaryEnd,
                failure,
                reqItem,
                resStart,
                resItem,
                resEnd,
            },
            definition.GetPayloads().ToArray()
        );
    }

    [Fact]
    public void should_yield_no_payloads_without_handshake_or_exchanges()
    {
        var nullHandshake = CreateDefinition(versions: [], messages: [], flavours: []);

        Assert.Empty(nullHandshake.GetPayloads());

        var emptyHandshake = new ProtocolDefinition(
            "Empty",
            1,
            new VersionNumber(1, 0),
            new VersionNumber(1, 0),
            [],
            [
                [new MessageType("Note", 0, 0, Role.Client, 10, null)],
            ],
            null,
            [],
            handshake: new HandshakeType(null, null, null)
        );

        Assert.Empty(emptyHandshake.GetPayloads());
    }
}

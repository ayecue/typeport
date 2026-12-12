using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator;
using Typeport.Duplex.TestSupport.Layouts;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Read;
using Typeport.Typedef.Core.Tags;
using static Typeport.Duplex.TestSupport.FixtureSetup;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests;

public class FixtureTests
{
    [Theory]
    [MemberData(nameof(GetLayoutNames), MemberType = typeof(FixtureSetup))]
    public void Should_lay_out_as_the_other_cores_do(string name)
    {
        var layout = LayoutCases[name];

        var actual = EncodeToHex(layout.Write);

        Assert.Equal(Fixtures[name], actual);
    }

    [Theory]
    [MemberData(nameof(GetLayoutNames), MemberType = typeof(FixtureSetup))]
    public void Should_read_a_layout_back_as_it_was(string name)
    {
        var reader = new BinaryReader(TestFrames.DecodeHex(Fixtures[name]));

        var rewrite = LayoutCases[name].Read(reader);

        reader.VerifyEnd();
        Assert.Equal(Fixtures[name], EncodeToHex(rewrite));
    }

    [Theory]
    [MemberData(nameof(GetBodyNames), MemberType = typeof(FixtureSetup))]
    public void Should_lay_out_a_message_body_as_the_other_cores_do(string name)
    {
        var body = Bodies[name];

        var actual = EncodeToHex(writer => body.GetMessageType().Write(body, writer));

        Assert.Equal(Fixtures[name], actual);
    }

    [Fact]
    public void Should_write_for_minor_0_as_the_other_cores_do()
    {
        var actual = EncodeToHex(
            writer => DefaultLayoutCodec.Write(writer, new DefaultLayout()),
            minor: 0
        );

        Assert.Equal(Fixtures[DefaultsOfMinor0], actual);
    }

    [Fact]
    public void Should_read_the_defaults_of_what_minor_0_left_out()
    {
        var reader = new BinaryReader(TestFrames.DecodeHex(Fixtures[DefaultsOfMinor0]))
        {
            Minor = 0,
        };

        var defaults = DefaultLayoutCodec.Read(reader);

        Assert.Equal((byte)7, defaults.Level);
    }

    [Fact]
    public void Should_read_every_optional_state_back()
    {
        var notes = new[] { "progressBody", "progressAbsentBody", "progressNullBody" }
            .Select(name =>
                TestSupport
                    .Calculator.ProgressCodec.Read(
                        new BinaryReader(TestFrames.DecodeHex(Fixtures[name]))
                    )
                    .Note
            )
            .Select(note => note.HasValue ? note.Value ?? "null" : "absent");

        Assert.Equal(["almost", "absent", "null"], notes);
    }

    [Fact]
    public void Should_refuse_a_text_that_is_not_utf8()
    {
        var reader = new BinaryReader(TestFrames.DecodeHex(Fixtures[MalformedTextBody]));

        var read = () => LogCodec.Read(reader);

        Assert.Throws<DecodeException>(read);
    }

    [Fact]
    public void Should_read_the_frames_of_a_batch_of_the_other_cores()
    {
        var batch = TestFrames.Decode(TestFrames.DecodeHex(Fixtures[NotificationBatch]));

        Assert.Equal(
            new TestBatch(
                Calculation.Definition.ChannelId,
                Role.Client,
                1,
                [$"Message(type 0, id none, body {Fixtures["logBody"]})"]
            ).ToString(),
            batch.ToString()
        );
    }

    [Fact]
    public void Should_read_the_alias_a_batch_of_the_other_cores_announced()
    {
        var logTexts = new List<string>();
        var hub = new Hub(() => 0);
        var transport = new Transport(hub, new MemoryDriver());
        _ = new CalculatorChannel(
            transport,
            new Logger(logTexts),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
        transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                0,
                (_, encoder) =>
                    encoder.WriteControl(
                        new Control(FrameKind.Open)
                        {
                            Core = new VersionNumber(1, 0),
                            Protocol = Calculation.Definition.Version,
                            Fingerprint = Calculation
                                .Definition.GetVersion(Calculation.Definition.Version.Minor)!
                                .Fingerprint,
                        }
                    )
            )
        );

        transport.Receive(TestFrames.DecodeHex(Fixtures[NotificationBatch]));
        transport.Receive(TestFrames.DecodeHex(Fixtures[AliasedBatch]));

        Assert.Equal(["adding", "adding"], logTexts);
    }

    [Fact]
    public void Should_cover_every_binary_fixture()
    {
        var caseNames = LayoutCases
            .Keys.Concat(Bodies.Keys)
            .Concat([NotificationBatch, AliasedBatch, DefaultsOfMinor0, MalformedTextBody])
            .Concat(Omissions);

        Assert.Equal(
            Fixtures.Keys.Order(StringComparer.Ordinal),
            caseNames.Order(StringComparer.Ordinal)
        );
    }
}

using System.Text.Json.Nodes;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using Typeport.Duplex.TestSupport.Layouts;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typedef.Core.Values;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;
using ExplorerProvider = Typeport.Duplex.TestSupport.Explorer.Provider;
using Layout = Typeport.Duplex.TestSupport.Layouts;

namespace Typeport.Duplex.TestSupport;

internal static class FixtureSetup
{
    internal static ProtocolBinding CopyBinding(
        ProtocolDefinition definition,
        ProtocolBinding source
    ) =>
        new(
            definition,
            definition.Messages.SelectMany(row => row).Select(source.GetMessage),
            definition.GetPayloads().Select(source.GetPayload)
        );

    internal const string NotificationBatch = "notificationBatch";
    internal const string AliasedBatch = "aliasedBatch";
    internal const string DefaultsOfMinor0 = "defaultsOfMinor0";
    internal const string MalformedTextBody = "malformedTextBody";

    internal static readonly string[] Omissions =
    [
        "failureBatch",
        "openBatch",
        "secureFirst",
        "secureSecond",
        "secureThird",
        "secureClientBatch",
        "secureProviderBatch",
        "core1SecureSecond",
    ];

    internal static readonly Dictionary<string, string> Fixtures = JsonNode
        .Parse(File.ReadAllText(Path.Combine(Scenario.Fixtures, "binary.json")))!
        .AsObject()
        .ToDictionary(entry => entry.Key, entry => (string)entry.Value!);

    internal sealed record Layout(
        Action<BinaryWriter> Write,
        Func<BinaryReader, Action<BinaryWriter>> Read
    );

    internal static Layout Create<T>(
        T value,
        Action<T, BinaryWriter> write,
        Func<BinaryReader, T> read
    ) =>
        new(
            writer => write(value, writer),
            reader =>
            {
                var copy = read(reader);
                return writer => write(copy, writer);
            }
        );

    internal static readonly Dictionary<string, Layout> LayoutCases = new()
    {
        ["defaults"] = Create(
            new DefaultLayout(),
            (value, writer) => DefaultLayoutCodec.Write(writer, value),
            DefaultLayoutCodec.Read
        ),
        ["example"] = Create(
            new Example("test", 300, true),
            (value, writer) => ExampleCodec.Write(writer, value),
            ExampleCodec.Read
        ),
        ["numbers"] = Create(
            new NumberLayout(
                255,
                65_535,
                4_000_000_000,
                9_007_199_254_740_991,
                -128,
                -32_768,
                int.MinValue,
                -9_007_199_254_740_991,
                -1.25f,
                0.1
            ),
            (value, writer) => NumberLayoutCodec.Write(writer, value),
            NumberLayoutCodec.Read
        ),
        ["flags"] = Create(
            new Flags(
                true,
                true,
                null,
                new Optional<bool?>(null),
                new Optional<string?>("t"),
                false,
                true,
                true
            ),
            (value, writer) => FlagsCodec.Write(writer, value),
            FlagsCodec.Read
        ),
        ["otherFlags"] = Create(
            new Flags(false, null, false, new Optional<bool?>(true), default, true, false, false),
            (value, writer) => FlagsCodec.Write(writer, value),
            FlagsCodec.Read
        ),
        ["characters"] = Create(
            new CharacterLayout('é', ['a', null, 0x1f600]),
            (value, writer) => CharacterLayoutCodec.Write(writer, value),
            CharacterLayoutCodec.Read
        ),
        ["printed"] = Create(
            new PrintLayout("a", true, false),
            (value, writer) => PrintLayoutCodec.Write(writer, value),
            PrintLayoutCodec.Read
        ),
        ["point"] = Create<Shape>(
            new Shape.Point(),
            (value, writer) => ShapeCodec.Write(writer, value),
            ShapeCodec.Read
        ),
        ["circle"] = Create<Shape>(
            new Shape.Circle(0.5),
            (value, writer) => ShapeCodec.Write(writer, value),
            ShapeCodec.Read
        ),
        ["rectangle"] = Create<Shape>(
            new Shape.Rectangle(2, 3, true),
            (value, writer) => ShapeCodec.Write(writer, value),
            ShapeCodec.Read
        ),
        ["keywords"] = Create(
            new KeywordLayout(Keyword.Match, [Keyword.Type]),
            (value, writer) => KeywordLayoutCodec.Write(writer, value),
            KeywordLayoutCodec.Read
        ),
        ["raw"] = Create(
            new Raw(
                0xdeadbeef,
                (1ul << 40) + 5,
                [1, 2, 3],
                [
                    [],
                    [255],
                ]
            ),
            (value, writer) => RawCodec.Write(writer, value),
            RawCodec.Read
        ),
        ["signals"] = Create(
            new SignalLayout(Signal.Kill, [Signal.Hang, Signal.Kill]),
            (value, writer) => SignalLayoutCodec.Write(writer, value),
            SignalLayoutCodec.Read
        ),
        ["entries"] = Create(
            new EntryLayout(
                new Dictionary<Signal, string> { [Signal.Hang] = "hang", [Signal.Kill] = "kill" },
                new Dictionary<string, byte> { ["ab"] = 3 }
            ),
            (value, writer) => EntryLayoutCodec.Write(writer, value),
            EntryLayoutCodec.Read
        ),
        ["label"] = Create(
            new LabelLayout("test", 300, true, "a"),
            (value, writer) => LabelLayoutCodec.Write(writer, value),
            LabelLayoutCodec.Read
        ),
        ["open"] = Create(
            new ExplorerProvider.Open("home", "disk"),
            (value, writer) => ExplorerProvider.OpenCodec.Write(writer, value),
            ExplorerProvider.OpenCodec.Read
        ),
        ["move"] = Create(
            new ExplorerProvider.Move(folder: "home", drive: "disk", reason: "sort"),
            (value, writer) => ExplorerProvider.MoveCodec.Write(writer, value),
            ExplorerProvider.MoveCodec.Read
        ),
        ["select"] = Create(
            new ExplorerProvider.Select(["a", "b"], [1, 2], "two"),
            (value, writer) => ExplorerProvider.SelectCodec.Write(writer, value),
            ExplorerProvider.SelectCodec.Read
        ),
    };

    internal static Progress CreateProgress(Optional<string?> note) =>
        new(
            Phase.Active,
            0.75,
            [
                new Step("exact", new Quotient.Exact(2)),
                new Step("remainder", new Quotient.WithRemainder(3, 1)),
                new Step("waiting", null),
            ],
            new Dictionary<string, uint> { ["done"] = 2, ["total"] = 3 },
            note
        );

    internal static byte[] CreateOpenBatch() => CreateOpenBatch(Calculation.Definition);

    internal static byte[] CreateOpenBatch(ProtocolDefinition protocol, ushort? minor = null) =>
        TestFrames.Encode(
            protocol.ChannelId,
            Role.Client,
            0,
            (_, encoder) =>
                encoder.WriteControl(
                    new Control(FrameKind.Open)
                    {
                        Id = 7,
                        Core = protocol.Core,
                        Protocol = new VersionNumber(
                            protocol.Version.Major,
                            minor ?? protocol.Version.Minor
                        ),
                        Fingerprint = protocol
                            .GetVersion(minor ?? protocol.Version.Minor)!
                            .Fingerprint,
                    }
                )
        );

    internal static readonly Dictionary<string, Message> Bodies = new()
    {
        ["logBody"] = new Log("adding"),
        ["progressBody"] = CreateProgress(new Optional<string?>("almost")),
        ["progressAbsentBody"] = CreateProgress(default),
        ["progressNullBody"] = CreateProgress(new Optional<string?>(null)),
    };

    internal static string EncodeToHex(
        Action<BinaryWriter> write,
        ushort minor = BinaryWriter.NewestMinor
    )
    {
        var writer = new BinaryWriter { Minor = minor };
        write(writer);
        return TestFrames.ToHex(writer.ToArray());
    }

    public static TheoryData<string> GetLayoutNames() => new(LayoutCases.Keys);

    public static TheoryData<string> GetBodyNames() => new(Bodies.Keys);

    internal sealed class Logger(List<string> logTexts) : CalculatorRouter
    {
        public override void HandleLog(Log message) => logTexts.Add(message.Text);
    }
}

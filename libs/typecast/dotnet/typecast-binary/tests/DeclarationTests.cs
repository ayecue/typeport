using System.Text;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.TestSupport.Binary.Declarations;
using static Typeport.Typecast.TestSupport.Support.BinaryCodecFixture;

namespace Typeport.Typecast.Binary.Tests;

public class DeclarationTests
{
    [Fact]
    public void should_read_a_struct_back_as_it_was_written()
    {
        var settings = new Settings(
            level: Level.Warning,
            signal: Signal.Hang,
            levels: new Dictionary<Level, Signal>
            {
                [Level.Info] = Signal.Hang,
                [Level.Error] = Signal.Kill,
            },
            aliases: new Dictionary<string, IReadOnlyList<string>> { ["ls"] = ["dir"] },
            lineLimits: new LineLimits(textPerLine: 80, tagsPerLine: 12),
            ratio: -0.25
        );
        var data = Encode(writer => SettingsCodec.Write(writer, settings));

        var read = Decode(SettingsCodec.Read, data);

        Assert.Equal(data, Encode(writer => SettingsCodec.Write(writer, read)));
        Assert.Equal(
            (Level.Warning, Signal.Hang, 80u, (uint?)12, -0.25),
            (
                read.Level,
                read.Signal,
                read.LineLimits!.TextPerLine,
                read.LineLimits.TagsPerLine,
                read.Ratio
            )
        );
        Assert.Equal(["dir"], read.Aliases!["ls"]);
    }

    [Fact]
    public void should_write_the_fields_a_struct_extends_before_its_own()
    {
        var program = new ScheduledProgram("backup", ["-q"], "guest", 300);

        var data = Encode(writer => ScheduledProgramCodec.Write(writer, program));

        Assert.Equal(
            [
                6,
                .. Encoding.UTF8.GetBytes("backup"),
                1,
                2,
                .. Encoding.UTF8.GetBytes("-q"),
                5,
                .. Encoding.UTF8.GetBytes("guest"),
                0xac,
                0x04,
            ],
            data
        );
        Assert.Equal(
            data,
            Encode(writer =>
                ScheduledProgramCodec.Write(writer, Decode(ScheduledProgramCodec.Read, data))
            )
        );
    }

    [Fact]
    public void should_read_each_variant_of_a_union_back()
    {
        Output[] outputs =
        [
            new Output.Text("done"),
            new Output.File("/var/log", append: true),
            new Output.Nothing(),
        ];

        var read = outputs
            .Select(output =>
                Decode(OutputCodec.Read, Encode(writer => OutputCodec.Write(writer, output)))
            )
            .ToArray();

        Assert.Equal(
            outputs.Select(output => output.GetType()),
            read.Select(output => output.GetType())
        );
        Assert.Equal(
            outputs.Select(output => Encode(writer => OutputCodec.Write(writer, output))),
            read.Select(output => Encode(writer => OutputCodec.Write(writer, output)))
        );
    }
}

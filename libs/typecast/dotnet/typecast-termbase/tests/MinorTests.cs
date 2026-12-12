using System.IO;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Termbase.Tests.MinorsSchema;
using static Typeport.Typecast.Termbase.Tests.Support.TermbaseCodecFixture;

namespace Typeport.Typecast.Termbase.Tests;

public class MinorTest
{
    [Fact]
    public void ShouldReadTheRustFixtureOfMinor0WithTheDefaultsAndFillsOfMinor1()
    {
        var text = ReadFixture(0);

        var value = Decode(SampleCodec.Read, text, 0);

        var dot = Assert.IsType<Shape.Dot>(value.Shapes[0]);
        var status = Assert.IsType<Report.Status>(value.Reports[0]);
        Assert.Equal((1, -2, 7, 1u), (dot.At.X, dot.At.Y, dot.At.Z, dot.Size));
        Assert.Equal(Side.Bottom, Assert.IsType<Shape.Mark>(value.Shapes[1]).Side);
        Assert.Equal(
            ("a~b", "a~b", (byte)2, 3u, (uint?)null, Side.Bottom),
            (
                status.Note.Title,
                status.Note.Heading,
                status.Note.Rank,
                status.Note.Count,
                status.Note.Limit,
                status.Level
            )
        );
        Assert.Equal(new[] { "new" }, status.Note.Tags);
        Assert.Equal(text, Encode(writer => SampleCodec.Write(writer, value), 0));
    }

    [Fact]
    public void ShouldReadAndWriteTheRustFixtureOfMinor1()
    {
        var text = ReadFixture(1);

        var value = Decode(SampleCodec.Read, text, 1);

        var dot = Assert.IsType<Shape.Dot>(value.Shapes[0]);
        var status = Assert.IsType<Report.Status>(value.Reports[0]);
        Assert.Equal((-9, 5u), (dot.At.Z, dot.Size));
        Assert.Equal(Side.Left, Assert.IsType<Shape.Mark>(value.Shapes[1]).Side);
        Assert.Equal(16384u, Assert.IsType<Shape.Ring>(value.Shapes[2]).Radius);
        Assert.Equal(
            ("other", (byte)9, 0u, (uint?)4, Side.Top),
            (
                status.Note.Heading,
                status.Note.Rank,
                status.Note.Count,
                status.Note.Limit,
                status.Level
            )
        );
        Assert.Empty(status.Note.Tags);
        Assert.Equal("hot", Assert.IsType<Report.Alert>(value.Reports[1]).Message);
        Assert.Equal(text, Encode(writer => SampleCodec.Write(writer, value), 1));
    }

    [Fact]
    public void ShouldOmitTheFieldsOfALaterMinor()
    {
        var dot = new Shape.Dot(new Point(1, -2, -9), 5);

        Assert.Equal("0,1,-2|", Encode(writer => ShapeCodec.Write(writer, dot), 0));
    }

    [Fact]
    public void ShouldNameTheItemAndBothMinorsOfAValueAnOlderMinorLacks()
    {
        var cases = new (Action<Write.TermbaseWriter> Write, string Item)[]
        {
            (writer => SideCodec.Write(writer, Side.Left), "Side.Left"),
            (writer => ShapeCodec.Write(writer, new Shape.Ring(new Point(0, 0), 1)), "Shape.Ring"),
            (writer => ReportCodec.Write(writer, new Report.Alert("")), "Report.Alert"),
        };

        foreach (var (write, item) in cases)
        {
            var error = Assert.Throws<EncodeException>(() => Encode(write, 0));

            Assert.Equal(
                (
                    EncodeFailure.Unavailable,
                    $"a value couldn't be encoded: `{item}` needs minor 1, but the writer writes minor 0"
                ),
                (error.Failure, error.Message)
            );
        }
    }

    private static string ReadFixture(int minor) =>
        File.ReadAllText(
            Path.Combine(AppContext.BaseDirectory, "Fixtures", $"Minors.{minor}.termbase")
        );
}

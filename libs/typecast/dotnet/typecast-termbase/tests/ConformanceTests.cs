using System.IO;
using Typeport.Typecast.TestSupport.Termbase.SceneSchema;
using static Typeport.Typecast.TestSupport.Support.TermbaseCodecFixture;

namespace Typeport.Typecast.Termbase.Tests;

public class ConformanceTest
{
    [Fact]
    public void should_read_the_rust_fixture_and_write_the_identical_text()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "Scene.termbase");
        var text = File.ReadAllText(path);

        var value = Decode(SceneCodec.Read, text);

        Assert.Equal(
            (ulong.MaxValue, (sbyte)-128, -9_007_199_254_740_993L, Side.Bottom, -20),
            (value.Id, value.Small, value.Offset, value.Side, value.Path[1].Y)
        );
        Assert.Equal("a;b\u001b\u0007\n\r~t\U0001F600", value.Title);
        Assert.Equal("hi", Assert.IsType<Shape.Label>(value.Shapes[2]).Text);
        Assert.Equal(new ushort[] { 3, 255, 4095, 16383 }, value.Pixels);
        Assert.Equal(
            (12.5, 90.0, 1.0),
            (value.Turns[0].X, value.Turns[0].Angle, value.Turns[0].Scale)
        );
        Assert.Equal(
            (-0.00390625, 1e-7, 0.1 + 0.2),
            (value.Turns[1].X, value.Turns[1].Angle, value.Turns[1].Scale)
        );
        Assert.Equal("caption", value.Caption?.Lines[0]);
        Assert.Null(value.Anchor);
        Assert.Equal(new uint?[] { 9, null }, value.Limits);
        Assert.Equal(text, Encode(writer => SceneCodec.Write(writer, value)));
    }

    [Fact]
    public void should_name_the_variant_and_field_path_of_a_failing_value()
    {
        var error = Assert.Throws<FieldException>(() => Decode(ShapeCodec.Read, "2,1,2.5,2|hi"));

        Assert.Equal(((uint?)2, "at.y is 2.5, not an integer"), (error.Variant, error.Message));
    }
}

using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typecast.TestSupport.Binary.GaugeSchema;
using Typeport.Typecast.TestSupport.Binary.RulerSchema;

namespace Typeport.Typecast.Binary.Tests;

public class ImportMinorTests
{
    [Fact]
    public void should_write_and_read_the_imported_types_at_the_minor_of_their_schema_that_the_minor_imports()
    {
        var gauge = new Gauge(
            new Ruler(3, 7),
            [new Ruler(marks: 2)],
            Unit.Inch,
            new Reading.Measured(new Ruler(marks: 9))
        );
        var writer = new BinaryWriter { Minor = 0 };

        GaugeCodec.Write(writer, gauge);

        var reader = new BinaryReader(writer.ToArray()) { Minor = 0 };
        var read = GaugeCodec.Read(reader);

        reader.VerifyEnd();
        Assert.Equal(
            (7u, 2u, Unit.Inch, "gauge"),
            (read.Ruler.Marks, read.Rulers[0].Marks, read.Unit, read.Label)
        );
        Assert.Equal(9u, Assert.IsType<Reading.Measured>(read.Reading).Value.Marks);
        Assert.Equal((0, 0), (writer.Minor, reader.Minor));
    }
}

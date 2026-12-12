using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Tests.GaugeSchema;
using Typeport.Typecast.Json.Tests.RulerSchema;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.Json.Tests;

public class ImportMinorTests
{
    [Fact]
    public void ShouldWriteTheImportedTypesAtTheMinorOfTheirSchemaThatTheMinorImports()
    {
        var gauge = new Gauge(
            new Ruler(marks: 7),
            unit: Unit.Inch,
            reading: new Reading.Measured(new Ruler(marks: 9))
        );
        var writer = new JsonWriter { Minor = 0 };

        GaugeCodec.Write(writer, gauge);

        var text = writer.GetText();

        Assert.Equal(
            "{\"ruler\":{\"length\":10,\"marks\":7},\"rulers\":[],\"unit\":\"Inch\",\"reading\":{\"Measured\":{\"length\":10,\"marks\":9}}}",
            text
        );
        Assert.Equal(0, writer.Minor);
        Assert.Equal(7u, GaugeCodec.Read(JsonReader.Parse(text)).Ruler.Marks);
    }
}

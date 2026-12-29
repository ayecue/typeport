using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Values;
using Typeport.Typecast.Json.Write;
using Typeport.Typecast.TestSupport.Json.GaugeSchema;
using Typeport.Typecast.TestSupport.Json.RulerSchema;

namespace Typeport.Typecast.Json.Tests;

public class ImportMinorTests
{
    [Fact]
    public void should_check_enum_keys_and_values_at_the_imported_minor()
    {
        var record = JsonValue.CreateRecord(UnitCodec.Json, JsonValue.Bool);
        var entries = new Dictionary<Unit, bool> { [Unit.Inch] = true };
        var writer = new JsonWriter { Minor = 0 };
        Assert.Throws<JsonEncodeException>(() => UnitCodec.Json.Write(writer, Unit.Inch));
        Assert.Throws<JsonEncodeException>(() => record.Write(writer, entries));
        writer.Clear();
        new JsonImportCodec<IReadOnlyDictionary<Unit, bool>>(record, 1).Write(writer, entries);
        Assert.Equal("{\"Inch\":true}", writer.GetText());
        Assert.Equal(0, writer.Minor);
    }

    [Fact]
    public void should_write_the_imported_types_at_the_minor_of_their_schema_that_the_minor_imports()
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

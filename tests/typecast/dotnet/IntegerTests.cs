using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Values;
using Typeport.Typecast.Json.Write;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Tests.Typecast;

public class IntegerTests
{
    [Fact]
    public void should_preserve_an_integer_beyond_javascript_number_precision()
    {
        var vector = TypecastVectorLoader.Load().Integers;
        var expectedValue = long.Parse(vector.Value);
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        byte[] bytes =
            folder == null
                ? vector.BinaryBytes
                : File.ReadAllBytes(Path.Combine(folder, "integer.bin"));
        var reader = new BinaryReader(bytes);
        var value = reader.ReadI64();
        reader.VerifyEnd();
        Assert.Equal(expectedValue, value);

        var writer = new JsonWriter();
        JsonValue.I64.Write(writer, value);
        Assert.Equal($"\"{vector.Value}\"", writer.GetText());
        if (folder != null)
            File.WriteAllBytes(Path.Combine(folder, "integer.json"), writer.ToBytes());
    }

    [Fact]
    public void should_reject_a_truncated_varint_and_an_overflowing_integer()
    {
        var vector = TypecastVectorLoader.Load().Integers;
        var binary = Assert.Throws<DecodeException>(() =>
            new BinaryReader(vector.TruncatedVarint).ReadI64()
        );
        Assert.Equal("unexpected end of input", binary.Message);
        var json = Assert.Throws<JsonDecodeException>(() =>
            JsonValue.I64.Read(JsonReader.Parse($"\"{vector.OverflowJson}\""))
        );
        Assert.Equal("the number is out of range", json.Failure);
    }
}

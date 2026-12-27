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
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        byte[] bytes =
            folder == null
                ? [0x81, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x20]
                : File.ReadAllBytes(Path.Combine(folder, "integer.bin"));
        var reader = new BinaryReader(bytes);
        var value = reader.ReadI64();
        reader.VerifyEnd();
        Assert.Equal(-9_007_199_254_740_993L, value);

        var writer = new JsonWriter();
        JsonValue.I64.Write(writer, value);
        Assert.Equal("\"-9007199254740993\"", writer.GetText());
        if (folder != null)
            File.WriteAllBytes(Path.Combine(folder, "integer.json"), writer.ToBytes());
    }

    [Fact]
    public void should_reject_a_truncated_varint_and_an_overflowing_integer()
    {
        var binary = Assert.Throws<DecodeException>(() => new BinaryReader([0x81, 0x80]).ReadI64());
        Assert.Equal("unexpected end of input", binary.Message);
        var json = Assert.Throws<JsonDecodeException>(() =>
            JsonValue.I64.Read(JsonReader.Parse("\"9223372036854775808\""))
        );
        Assert.Equal("the number is out of range", json.Failure);
    }
}

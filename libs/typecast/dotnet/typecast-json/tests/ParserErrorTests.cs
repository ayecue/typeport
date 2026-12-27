using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Values;

namespace Typeport.Typecast.Json.Tests;

public class ParserErrorTests
{
    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("true false")]
    [InlineData("tru")]
    [InlineData("fals")]
    [InlineData("nul")]
    [InlineData("{1:2}")]
    [InlineData("{\"a\" 1}")]
    [InlineData("{\"a\":1,}")]
    [InlineData("[1,]")]
    [InlineData("[1 2]")]
    [InlineData("\"unterminated")]
    [InlineData("\"raw\nline\"")]
    [InlineData("\"\\x\"")]
    [InlineData("\"\\u123\"")]
    [InlineData("\"\\uD83D\"")]
    [InlineData("\"\\uDC00\"")]
    [InlineData("-")]
    [InlineData("1.")]
    [InlineData("1e+")]
    [InlineData("01")]
    public void should_reject_malformed_json_syntax(string input)
    {
        Assert.Throws<JsonDecodeException>(() =>
        {
            var reader = JsonReader.Parse(input);
            _ = JsonValue.String.Read(reader);
        });
    }

    [Fact]
    public void should_reject_out_of_range_numbers_non_finite_floats_and_invalid_chars()
    {
        Assert.Throws<JsonDecodeException>(() => JsonValue.U8.Read(JsonReader.Parse("256")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.U8.Read(JsonReader.Parse("-1")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.I8.Read(JsonReader.Parse("-129")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.I8.Read(JsonReader.Parse("128")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.U16.Read(JsonReader.Parse("65536")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.I16.Read(JsonReader.Parse("-32769")));
        Assert.Throws<JsonDecodeException>(() =>
            JsonValue.U32.Read(JsonReader.Parse("4294967296"))
        );
        Assert.Throws<JsonDecodeException>(() =>
            JsonValue.I32.Read(JsonReader.Parse("2147483648"))
        );
        Assert.Throws<JsonDecodeException>(() => JsonValue.U64.Read(JsonReader.Parse("\"-1\"")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.F32.Read(JsonReader.Parse("1e40")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.Char.Read(JsonReader.Parse("\"\"")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.Char.Read(JsonReader.Parse("\"ab\"")));
    }
}

using System.Text;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Json.Envelope;
using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Values;
using Typeport.Typecast.Json.Write;
using Typeport.Typecast.TestSupport.Support;

namespace Typeport.Typecast.Json.Tests.Values;

public class ValueTests
{
    [Fact]
    public void should_write64_bit_integers_as_strings()
    {
        Assert.Equal("\"18446744073709551615\"", JsonText.Write(JsonValue.U64, ulong.MaxValue));
        Assert.Equal(
            -9_007_199_254_740_993L,
            JsonValue.I64.Read(JsonReader.Parse("\"-9007199254740993\""))
        );
        Assert.Throws<JsonDecodeException>(() => JsonValue.U64.Read(JsonReader.Parse("7")));
    }

    [Theory]
    [InlineData("1.5", "line 1, column 1: expected an integer, not a fraction")]
    [InlineData("256", "line 1, column 1: the number is out of range")]
    [InlineData("01", "line 1, column 2: the document continues after its value")]
    public void should_reject_numbers_that_are_not_integers_in_range(string text, string message)
    {
        Assert.Equal(
            message,
            Assert
                .Throws<JsonDecodeException>(() =>
                    JsonReader.Parse(text).ReadDocument(JsonValue.U8.Read)
                )
                .Message
        );
    }

    [Fact]
    public void should_write_bytes_as_base64()
    {
        byte[] bytes = [0, 1, 254, 255];

        Assert.Equal("\"AAH+/w==\"", JsonText.Write(JsonValue.Bytes, bytes));
        Assert.Equal(bytes, JsonValue.Bytes.Read(JsonReader.Parse("\"AAH+/w==\"")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.Bytes.Read(JsonReader.Parse("\"*\"")));
    }

    [Theory]
    [InlineData("", "")]
    [InlineData("plain é東", "plain é東")]
    [InlineData("\"start", "\\\"start")]
    [InlineData("end\\", "end\\\\")]
    [InlineData("a\n\r\t\b\fb\u0001c", "a\\n\\r\\t\\b\\fb\\u0001c")]
    [InlineData("a😀b😀\"😀", "a😀b😀\\\"😀")]
    public void should_escape_only_the_characters_that_need_it(string value, string content)
    {
        Assert.Equal($"\"{content}\"", JsonWriter.FormatStringLiteral(value));
    }

    [Fact]
    public void should_write_text_that_grows_when_escaped()
    {
        var controls = new string('\u0001', 1000);
        var quotes = new string('"', 1000);
        var expected = string.Concat(Enumerable.Repeat("\\u0001", 1000).Append("é😀"));

        Assert.Equal($"\"{expected}\"", JsonWriter.FormatStringLiteral(controls + "é😀"));
        Assert.Equal(
            quotes,
            JsonValue.String.Read(JsonReader.Parse(JsonText.Write(JsonValue.String, quotes)))
        );
    }

    [Fact]
    public void should_escape_unpaired_surrogates()
    {
        Assert.Equal("\"a\\ud83d\"", JsonWriter.FormatStringLiteral("a\ud83d"));
        Assert.Equal("\"\\ude00\\ud83db\"", JsonWriter.FormatStringLiteral("\ude00\ud83db"));
    }

    [Fact]
    public void should_read_escapes_and_surrogate_pairs()
    {
        Assert.Equal(
            "a\"\\/\b\f\n\r\té😀",
            JsonValue.String.Read(
                JsonReader.Parse("\"a\\\"\\\\\\/\\b\\f\\n\\r\\t\\u00e9\\ud83d\\ude00\"")
            )
        );
        Assert.Throws<JsonDecodeException>(() =>
            JsonValue.String.Read(JsonReader.Parse("\"\\ud83d\""))
        );
    }

    [Fact]
    public void should_read_a_char_of_one_code_point()
    {
        Assert.Equal(0x1F600, JsonValue.Char.Read(JsonReader.Parse("\"😀\"")));
        Assert.Equal("\"😀\"", JsonText.Write(JsonValue.Char, 0x1F600));
        Assert.Throws<JsonDecodeException>(() => JsonValue.Char.Read(JsonReader.Parse("\"ab\"")));
        Assert.Throws<JsonDecodeException>(() => JsonValue.Char.Read(JsonReader.Parse("\"\"")));
    }

    [Theory]
    [InlineData("[\n  1,\n  2 3]", 3, 5, "expected `,` or `]`")]
    [InlineData("[1] 2", 1, 5, "the document continues after its value")]
    [InlineData("\"é\u0001\"", 1, 3, "a string contains an unescaped control character")]
    [InlineData("[\"😀\" 1]", 1, 6, "expected `,` or `]`")]
    public void should_report_the_line_and_column_of_a_syntax_error(
        string text,
        int line,
        int column,
        string failure
    )
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            JsonValue.CreateList(JsonValue.String).Read(JsonReader.Parse(text))
        );

        Assert.Equal(
            (failure, new JsonLocation("", line, column)),
            (exception.Failure, exception.Location)
        );
    }

    [Fact]
    public void should_reject_documents_beyond_the_nesting_depth_limit()
    {
        var document = new string('[', 300) + new string(']', 300);
        var exception = Assert.Throws<JsonDecodeException>(() =>
            JsonValue.CreateList(JsonValue.U8).Read(JsonReader.Parse(document))
        );

        Assert.Equal("value nesting exceeds 256 levels", exception.Failure);
    }

    [Fact]
    public void should_refuse_input_that_is_not_utf8()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            JsonValue.String.Read(JsonReader.Parse(new byte[] { 0x22, 0xff, 0x22 }))
        );

        Assert.Equal("the input isn't UTF-8", exception.Failure);
    }

    [Theory]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    [InlineData(double.NegativeInfinity)]
    public void should_refuse_numbers_json_cannot_represent(double value)
    {
        var exception = Assert.Throws<JsonEncodeException>(() =>
            JsonText.Write(JsonValue.F64, value)
        );

        Assert.Equal(JsonEncodeFailure.NonFinite, exception.Failure);
    }

    [Fact]
    public void should_write_floats_as_their_shortest_text()
    {
        Assert.Equal("0.1", JsonText.Write(JsonValue.F32, 0.1f));
        Assert.Equal("-2.5", JsonText.Write(JsonValue.F64, -2.5));
        Assert.Equal("3", JsonText.Write(JsonValue.F64, 3));
    }

    [Fact]
    public void should_write_strings_without_bare_newlines()
    {
        Assert.Equal(
            "\"line\\nnext\\u0001\\ud800\"",
            JsonText.Write(JsonValue.String, "line\nnext\u0001\ud800")
        );
    }

    [Fact]
    public void should_separate_the_values_of_a_reused_writer()
    {
        var writer = new JsonWriter();

        JsonValue.CreateList(JsonValue.U8).Write(writer, [1, 2]);
        writer.Clear();
        JsonValue
            .CreateList(JsonValue.CreateList(JsonValue.U8))
            .Write(
                writer,
                [
                    [3],
                    [],
                ]
            );

        Assert.Equal("[[3],[]]", writer.GetText());
    }

    [Fact]
    public void should_find_a_newline_at_a_nonzero_offset_with_the_maximum_limit()
    {
        var bytes = Encoding.UTF8.GetBytes("1\n2\n");
        Assert.Equal(
            new RecordSpan(2, 3, 4),
            NewlineEnvelope.Instance.FindRecord(bytes, 2, bytes.Length, int.MaxValue)
        );
    }

    [Fact]
    public void should_find_the_record_before_a_newline()
    {
        var bytes = Encoding.UTF8.GetBytes("{\"a\":1}\n{");

        Assert.Equal(
            new RecordSpan(0, 7, 8),
            NewlineEnvelope.Instance.FindRecord(bytes, 0, bytes.Length, 64)
        );
        Assert.Null(
            NewlineEnvelope.Instance.FindRecord(Encoding.UTF8.GetBytes("{\"a\":"), 0, 5, 64)
        );
        Assert.Throws<StreamException>(() =>
            NewlineEnvelope.Instance.FindRecord(Encoding.UTF8.GetBytes("12345"), 0, 5, 4)
        );
    }

    [Fact]
    public void should_reject_an_unpaired_surrogate_in_a_string()
    {
        var error = Assert.Throws<JsonDecodeException>(() =>
            JsonValue.String.Read(JsonReader.Parse("\"a\ud800\""))
        );

        Assert.Contains("an unpaired surrogate", error.Message);
    }
}

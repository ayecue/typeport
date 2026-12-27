using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.TestSupport.Json.Declarations;
using Typeport.Typecast.TestSupport.Support;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Tests;

public class DeclarationTests
{
    [Fact]
    public void should_match_the_rust_and_typescript_codecs()
    {
        Assert.Equal(
            SettingsFixture.SettingsText,
            JsonText.Write(SettingsCodec.Write, SettingsFixture.CreateSettings())
        );
    }

    [Fact]
    public void should_read_a_field_by_its_previous_name_and_write_it_by_its_name()
    {
        var account = AccountCodec.Read(JsonReader.Parse("{\"userName\":\"root\"}"));

        Assert.Equal("root", account.Login);
        Assert.Equal("{\"login\":\"root\"}", JsonText.Write(AccountCodec.Write, account));
    }

    [Fact]
    public void should_write_and_read_a_field_by_its_json_name()
    {
        var tool = new Tool("./tool.json");

        Assert.StartsWith("{\"$schema\":\"./tool.json\",", JsonText.Write(ToolCodec.Write, tool));
        Assert.Equal(
            "./tool.json",
            ToolCodec.Read(JsonReader.Parse("{\"$schema\":\"./tool.json\"}")).Schema
        );
    }

    [Fact]
    public void should_write_and_read_the_members_of_an_enumeration_tagged_lower_case_in_lowercase()
    {
        var tool = new Tool(dialect: Dialect.MiniScript);

        Assert.EndsWith("\"dialect\":\"miniscript\"}", JsonText.Write(ToolCodec.Write, tool));
        Assert.Equal(
            Dialect.MiniScript,
            ToolCodec.Read(JsonReader.Parse("{\"dialect\":\"miniscript\"}")).Dialect
        );
    }

    [Fact]
    public void should_read_a_struct_back_as_it_was_written()
    {
        var read = SettingsCodec.Read(JsonReader.Parse(SettingsFixture.SettingsText));

        Assert.Equal(SettingsFixture.SettingsText, JsonText.Write(SettingsCodec.Write, read));
        Assert.Equal((Level?)Level.Warning, read.Level);
        Assert.Equal(["dir"], read.Aliases!["ls"]);
    }

    [Fact]
    public void should_write_nullable_values_as_null()
    {
        Assert.Equal(
            "{\"textPerLine\":256,\"tagsPerLine\":null}",
            JsonText.Write(LineLimitsCodec.Write, new LineLimits())
        );
    }

    [Fact]
    public void should_read_the_defaults_of_absent_fields()
    {
        var read = SettingsCodec.Read(JsonReader.Parse("{}"));

        Assert.Equal(
            JsonText.Write(SettingsCodec.Write, new Settings()),
            JsonText.Write(SettingsCodec.Write, read)
        );
    }

    [Fact]
    public void should_read_fields_in_any_order_and_skip_unknown_ones()
    {
        var read = LineLimitsCodec.Read(
            JsonReader.Parse(
                "{ \"unknown\": [1, {\"a\": null}], \"tagsPerLine\": 4, \"textPerLine\": 9 }"
            )
        );

        Assert.Equal((9u, (uint?)4), (read.TextPerLine, read.TagsPerLine));
    }

    [Fact]
    public void should_write_the_fields_of_extended_structs_into_one_object()
    {
        var program = new ScheduledProgram("backup", ["-q"], "guest", 30);
        var text = JsonText.Write(ScheduledProgramCodec.Write, program);

        Assert.Equal(
            "{\"name\":\"backup\",\"params\":[\"-q\"],\"user\":\"guest\",\"delay\":30}",
            text
        );
        Assert.Equal(
            text,
            JsonText.Write(
                ScheduledProgramCodec.Write,
                ScheduledProgramCodec.Read(JsonReader.Parse(text))
            )
        );
    }

    [Theory]
    [InlineData("{\"set-name\":\"a\"}")]
    [InlineData("{\"reset-all\":{}}")]
    public void should_read_a_kebab_case_union_back_as_it_was_written(string text)
    {
        Assert.Equal(
            text,
            JsonText.Write(ChangeCodec.Write, ChangeCodec.Read(JsonReader.Parse(text)))
        );
    }

    [Fact]
    public void should_reject_unknown_fields_of_structs_and_variants_when_the_reader_rejects_them()
    {
        var program = Assert.Throws<JsonDecodeException>(() =>
            ScheduledProgramCodec.Read(
                JsonReader.Parse(
                    "{\"name\":\"a\",\"delay\":1,\"usr\":\"b\"}",
                    rejectsUnknownFields: true
                )
            )
        );
        var output = Assert.Throws<JsonDecodeException>(() =>
            OutputCodec.Read(
                JsonReader.Parse(
                    "{\"File\":{\"path\":\"/a\",\"apend\":true}}",
                    rejectsUnknownFields: true
                )
            )
        );

        Assert.Equal(
            "`usr` at line 1, column 23: `usr` isn't a field of `ScheduledProgram`",
            program.Message
        );
        Assert.Equal(
            "`File.apend` at line 1, column 22: `apend` isn't a field of `Output.File`",
            output.Message
        );
        Assert.Equal(
            "`Nothing.x` at line 1, column 13: `x` isn't a field of `Output.Nothing`",
            Assert
                .Throws<JsonDecodeException>(() =>
                    OutputCodec.Read(
                        JsonReader.Parse("{\"Nothing\":{\"x\":1}}", rejectsUnknownFields: true)
                    )
                )
                .Message
        );
    }

    [Fact]
    public void should_skip_unknown_fields_by_default()
    {
        var read = ScheduledProgramCodec.Read(
            JsonReader.Parse("{\"name\":\"a\",\"delay\":1,\"usr\":\"b\"}")
        );

        Assert.Equal(1u, read.Delay);
    }

    [Fact]
    public void should_read_kebab_case_record_keys()
    {
        var read = SettingsCodec.Read(JsonReader.Parse("{\"features\":{\"map-shorthand\":true}}"));

        Assert.True(read.Features[Feature.MapShorthand]);
        Assert.True(
            SettingsCodec.Read(JsonReader.Parse("{\"features\":{\"Strict\":true}}")).Features[
                Feature.StrictMode
            ]
        );
        Assert.ThrowsAny<Exception>(() =>
            SettingsCodec.Read(JsonReader.Parse("{\"features\":{\"MapShorthand\":true}}"))
        );
    }

    [Theory]
    [InlineData("{\"Text\":\"hi\"}")]
    [InlineData("{\"File\":{\"path\":\"/log\",\"append\":true}}")]
    [InlineData("{\"Nothing\":{}}")]
    public void should_read_a_union_back_as_it_was_written(string text)
    {
        Assert.Equal(
            text,
            JsonText.Write(OutputCodec.Write, OutputCodec.Read(JsonReader.Parse(text)))
        );
    }

    [Fact]
    public void should_read_overlays_with_absent_and_null_fields()
    {
        var profile = ProfileCodec.Read(
            JsonReader.Parse(
                "{\"settings\":{\"maxChars\":100,\"lineLimits\":null},\"program\":null}"
            )
        );

        Assert.Null(profile.Program);
        Assert.Equal((uint?)100, profile.Settings!.MaxChars);
        Assert.True(profile.Settings.LineLimits.HasValue);
        Assert.Null(profile.Settings.LineLimits.Value);
        Assert.Null(profile.Settings.Name);
    }

    [Fact]
    public void should_report_a_missing_required_field_at_its_object()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            GameProgramCodec.Read(JsonReader.Parse("{\n  \"user\": \"root\"\n}"))
        );

        Assert.Equal("the field `name` is missing", exception.Failure);
        Assert.Equal(new JsonLocation("", 1, 1), exception.Location);
    }

    [Fact]
    public void should_report_the_path_line_and_column_of_a_value_of_another_type()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            SettingsCodec.Read(
                JsonReader.Parse("{\n  \"lineLimits\": {\n    \"textPerLine\": \"many\"\n  }\n}")
            )
        );

        Assert.Equal(
            "`lineLimits.textPerLine` at line 3, column 20: expected a number, not a string",
            exception.Message
        );
    }

    [Fact]
    public void should_report_where_a_value_violates_its_requirement()
    {
        var length = Assert.Throws<JsonValidationException>(() =>
            SettingsCodec.Read(
                JsonReader.Parse("{\"aliases\":{\"ls\":[],\"\":[\"x\"]}}", validates: true)
            )
        );
        var minimum = Assert.Throws<JsonValidationException>(() =>
            SettingsCodec.Read(JsonReader.Parse("{\"maxChars\": 0}", validates: true))
        );

        Assert.Equal(
            "`aliases[\"\"]` at line 1, column 21: fewer bytes, items or entries than the 1 required",
            length.Message
        );
        Assert.Equal(Requirement.Minimum, minimum.Requirement);
        Assert.Equal("`maxChars` at line 1, column 14: below the minimum of 1", minimum.Message);
    }

    [Fact]
    public void should_skip_requirements_without_validation()
    {
        Assert.Equal(0u, SettingsCodec.Read(JsonReader.Parse("{\"maxChars\": 0}")).MaxChars);
    }

    [Theory]
    [InlineData("{\"Pipe\":{}}", "`Pipe` at line 1, column 9: `Pipe` isn't a variant of `Output`")]
    [InlineData(
        "{\"Text\":\"a\",\"Nothing\":{}}",
        "line 1, column 1: a union value is an object with exactly one entry, named after its variant"
    )]
    public void should_reject_an_unknown_or_second_variant(string text, string message)
    {
        Assert.Equal(
            message,
            Assert
                .Throws<JsonDecodeException>(() => OutputCodec.Read(JsonReader.Parse(text)))
                .Message
        );
    }

    [Fact]
    public void should_reject_an_unknown_member()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            SettingsCodec.Read(JsonReader.Parse("{\"level\":\"Loud\"}"))
        );

        Assert.Equal(
            "`level` at line 1, column 10: `Loud` isn't a member of `Level`; the members are `Info`, `Warning`, `Error`",
            exception.Message
        );
    }

    [Fact]
    public void should_read_the_last_entry_of_a_key_that_appears_twice_as_json_parse_does()
    {
        Assert.Equal(
            "b",
            SettingsCodec.Read(JsonReader.Parse("{\"name\":\"a\",\"name\":\"b\"}")).Name
        );
        Assert.Equal(
            Signal.Kill,
            SettingsCodec
                .Read(JsonReader.Parse("{\"levels\":{\"Info\":\"Hang\",\"Info\":\"Kill\"}}"))
                .Levels[Level.Info]
        );
        Assert.Equal(
            256u,
            LineLimitsCodec.Read(JsonReader.Parse("{\"other\":1,\"other\":2}")).TextPerLine
        );
    }

    [Fact]
    public void should_read_an_integer_written_with_a_fraction_or_an_exponent_as_json_parse_does()
    {
        var limits = LineLimitsCodec.Read(
            JsonReader.Parse("{\"textPerLine\":1.0,\"tagsPerLine\":1e2}")
        );

        Assert.Equal(1u, limits.TextPerLine);
        Assert.Equal(100u, limits.TagsPerLine);
        Assert.Equal(
            "`textPerLine` at line 1, column 16: expected an integer, not a fraction",
            Assert
                .Throws<JsonDecodeException>(() =>
                    LineLimitsCodec.Read(JsonReader.Parse("{\"textPerLine\":1.5}"))
                )
                .Message
        );
    }

    [Fact]
    public void should_report_a_syntax_error_before_the_values_before_it()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            SettingsCodec.Read(JsonReader.Parse("{\"maxChars\":\"many\",}"))
        );

        Assert.Equal("line 1, column 20: expected a key", exception.Message);
    }
}

using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Tests.Declarations;
using Typeport.Typecast.Json.Tests.Support;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Tests;

public class DeclarationTests
{
    [Fact]
    public void ShouldWriteTheTextTheRustAndTypeScriptCodecsWrite()
    {
        Assert.Equal(
            SettingsFixture.SettingsText,
            JsonText.Write(SettingsCodec.Write, SettingsFixture.CreateSettings())
        );
    }

    [Fact]
    public void ShouldReadAFieldByItsPreviousNameAndWriteItByItsName()
    {
        var account = AccountCodec.Read(JsonReader.Parse("{\"userName\":\"root\"}"));

        Assert.Equal("root", account.Login);
        Assert.Equal("{\"login\":\"root\"}", JsonText.Write(AccountCodec.Write, account));
    }

    [Fact]
    public void ShouldWriteAndReadAFieldByItsJsonName()
    {
        var tool = new Tool("./tool.json");

        Assert.StartsWith("{\"$schema\":\"./tool.json\",", JsonText.Write(ToolCodec.Write, tool));
        Assert.Equal(
            "./tool.json",
            ToolCodec.Read(JsonReader.Parse("{\"$schema\":\"./tool.json\"}")).Schema
        );
    }

    [Fact]
    public void ShouldWriteAndReadTheMembersOfAnEnumerationTaggedLowerCaseInLowercase()
    {
        var tool = new Tool(dialect: Dialect.MiniScript);

        Assert.EndsWith("\"dialect\":\"miniscript\"}", JsonText.Write(ToolCodec.Write, tool));
        Assert.Equal(
            Dialect.MiniScript,
            ToolCodec.Read(JsonReader.Parse("{\"dialect\":\"miniscript\"}")).Dialect
        );
    }

    [Fact]
    public void ShouldReadAStructBackAsItWasWritten()
    {
        var read = SettingsCodec.Read(JsonReader.Parse(SettingsFixture.SettingsText));

        Assert.Equal(SettingsFixture.SettingsText, JsonText.Write(SettingsCodec.Write, read));
        Assert.Equal((Level?)Level.Warning, read.Level);
        Assert.Equal(["dir"], read.Aliases!["ls"]);
    }

    [Fact]
    public void ShouldWriteNullableValuesAsNull()
    {
        Assert.Equal(
            "{\"textPerLine\":256,\"tagsPerLine\":null}",
            JsonText.Write(LineLimitsCodec.Write, new LineLimits())
        );
    }

    [Fact]
    public void ShouldReadTheDefaultsOfAbsentFields()
    {
        var read = SettingsCodec.Read(JsonReader.Parse("{}"));

        Assert.Equal(
            JsonText.Write(SettingsCodec.Write, new Settings()),
            JsonText.Write(SettingsCodec.Write, read)
        );
    }

    [Fact]
    public void ShouldReadFieldsInAnyOrderAndSkipUnknownOnes()
    {
        var read = LineLimitsCodec.Read(
            JsonReader.Parse(
                "{ \"unknown\": [1, {\"a\": null}], \"tagsPerLine\": 4, \"textPerLine\": 9 }"
            )
        );

        Assert.Equal((9u, (uint?)4), (read.TextPerLine, read.TagsPerLine));
    }

    [Fact]
    public void ShouldWriteTheFieldsOfExtendedStructsIntoOneObject()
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
    public void ShouldReadAKebabCaseUnionBackAsItWasWritten(string text)
    {
        Assert.Equal(
            text,
            JsonText.Write(ChangeCodec.Write, ChangeCodec.Read(JsonReader.Parse(text)))
        );
    }

    [Fact]
    public void ShouldRejectUnknownFieldsOfStructsAndVariantsWhenTheReaderRejectsThem()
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
    public void ShouldSkipUnknownFieldsByDefault()
    {
        var read = ScheduledProgramCodec.Read(
            JsonReader.Parse("{\"name\":\"a\",\"delay\":1,\"usr\":\"b\"}")
        );

        Assert.Equal(1u, read.Delay);
    }

    [Fact]
    public void ShouldReadKebabCaseRecordKeys()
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
    public void ShouldReadAUnionBackAsItWasWritten(string text)
    {
        Assert.Equal(
            text,
            JsonText.Write(OutputCodec.Write, OutputCodec.Read(JsonReader.Parse(text)))
        );
    }

    [Fact]
    public void ShouldReadOverlaysWithAbsentAndNullFields()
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
    public void ShouldReportAMissingRequiredFieldAtItsObject()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            GameProgramCodec.Read(JsonReader.Parse("{\n  \"user\": \"root\"\n}"))
        );

        Assert.Equal("the field `name` is missing", exception.Failure);
        Assert.Equal(new JsonLocation("", 1, 1), exception.Location);
    }

    [Fact]
    public void ShouldReportThePathLineAndColumnOfAValueOfAnotherType()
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
    public void ShouldReportWhereAValueViolatesItsRequirement()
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
    public void ShouldSkipRequirementsWithoutValidation()
    {
        Assert.Equal(0u, SettingsCodec.Read(JsonReader.Parse("{\"maxChars\": 0}")).MaxChars);
    }

    [Theory]
    [InlineData("{\"Pipe\":{}}", "`Pipe` at line 1, column 9: `Pipe` isn't a variant of `Output`")]
    [InlineData(
        "{\"Text\":\"a\",\"Nothing\":{}}",
        "line 1, column 1: a union value is an object with exactly one entry, named after its variant"
    )]
    public void ShouldRejectAnUnknownOrSecondVariant(string text, string message)
    {
        Assert.Equal(
            message,
            Assert
                .Throws<JsonDecodeException>(() => OutputCodec.Read(JsonReader.Parse(text)))
                .Message
        );
    }

    [Fact]
    public void ShouldRejectAnUnknownMember()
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
    public void ShouldReadTheLastEntryOfAKeyThatAppearsTwiceAsJsonParseDoes()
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
    public void ShouldReadAnIntegerWrittenWithAFractionOrAnExponentAsJsonParseDoes()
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
    public void ShouldReportASyntaxErrorBeforeTheValuesBeforeIt()
    {
        var exception = Assert.Throws<JsonDecodeException>(() =>
            SettingsCodec.Read(JsonReader.Parse("{\"maxChars\":\"many\",}"))
        );

        Assert.Equal("line 1, column 20: expected a key", exception.Message);
    }
}

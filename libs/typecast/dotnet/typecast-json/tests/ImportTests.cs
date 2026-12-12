using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Tests.LimitsSchema;
using Typeport.Typecast.Json.Tests.PanelSchema;
using Typeport.Typecast.Json.Tests.ScreenSchema;
using Typeport.Typecast.Json.Tests.Support;

namespace Typeport.Typecast.Json.Tests;

public class ImportTests
{
    [Fact]
    public void ShouldUseTheClassesOfTheImportedSchema()
    {
        var screen = new Screen(new Limits(80, 4), Level.Info, 3);
        var text = JsonText.Write(ScreenCodec.Write, screen);

        Assert.Equal(
            "{\"limits\":{\"textPerLine\":80,\"tagsPerLine\":4},\"level\":\"Info\",\"lines\":3}",
            text
        );
        Assert.Equal(
            text,
            JsonText.Write(ScreenCodec.Write, ScreenCodec.Read(JsonReader.Parse(text)))
        );
        Assert.IsType<Limits>(new Screen().Limits);
    }

    [Fact]
    public void ShouldWriteTheFieldsOfAFlattenedImportedStructBesideItsOwn()
    {
        var terminal = TerminalCodec.Read(JsonReader.Parse("{\"name\":\"t\",\"textPerLine\":40}"));

        Assert.Equal(("t", 40u), (terminal.Name, terminal.TextPerLine));
        Assert.Equal(
            "{\"name\":\"t\",\"textPerLine\":40}",
            JsonText.Write(TerminalCodec.Write, terminal)
        );
    }

    [Fact]
    public void ShouldValidateAnImportedTypeAsItsSchemaDeclaresItAlsoUnderAnAlias()
    {
        Assert.Throws<JsonValidationException>(() =>
            PanelCodec.Read(JsonReader.Parse("{\"limits\":{\"textPerLine\":0}}", validates: true))
        );
        Assert.Equal(Level.Info, new Panel().Level);
    }
}

using Typeport.Typecast.Json.Errors;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.TestSupport.Json.LimitsSchema;
using Typeport.Typecast.TestSupport.Json.PanelSchema;
using Typeport.Typecast.TestSupport.Json.ScreenSchema;
using Typeport.Typecast.TestSupport.Support;

namespace Typeport.Typecast.Json.Tests;

public class ImportTests
{
    [Fact]
    public void should_use_the_classes_of_the_imported_schema()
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
    public void should_write_the_fields_of_a_flattened_imported_struct_beside_its_own()
    {
        var terminal = TerminalCodec.Read(JsonReader.Parse("{\"name\":\"t\",\"textPerLine\":40}"));

        Assert.Equal(("t", 40u), (terminal.Name, terminal.TextPerLine));
        Assert.Equal(
            "{\"name\":\"t\",\"textPerLine\":40}",
            JsonText.Write(TerminalCodec.Write, terminal)
        );
    }

    [Fact]
    public void should_validate_an_imported_type_as_its_schema_declares_it_also_under_an_alias()
    {
        Assert.Throws<JsonValidationException>(() =>
            PanelCodec.Read(JsonReader.Parse("{\"limits\":{\"textPerLine\":0}}", validates: true))
        );
        Assert.Equal(Level.Info, new Panel().Level);
    }
}

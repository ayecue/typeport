using System.Collections.Generic;
using Typeport.Typedef.Core.Values;
using Typeport.Typedef.TestSupport.Declarations;

namespace Typeport.Typedef.Core.Tests;

public class DeclarationTests
{
    [Fact]
    public void should_give_a_struct_tag_value_as_a_dictionary_of_its_fields()
    {
        var tag = Typedef.Core.Tags.Tag.Find(LineLimits.StructType.Fields[0].Tags, "scale");

        Assert.Equal(
            new Dictionary<string, object?> { ["units"] = 256u, ["per"] = 360u },
            tag?.Value
        );
    }

    [Fact]
    public void should_default_lists_and_records_to_their_literals()
    {
        var settings = new Settings();

        Assert.Equal(["src", "gs"], settings.Extensions);
        Assert.Equal(
            new Dictionary<Level, Signal> { [Level.Error] = Signal.Kill },
            settings.Levels
        );
        Assert.Empty(settings.Variables);
        Assert.Null(settings.LineLimits);
    }

    [Fact]
    public void should_use_given_lists_and_records()
    {
        var settings = new Settings(extensions: [], levels: new Dictionary<Level, Signal>());

        Assert.Empty(settings.Extensions);
        Assert.Empty(settings.Levels);
    }

    [Fact]
    public void should_pass_the_fields_a_struct_extends_to_its_base()
    {
        var program = new GameProgram("backup");
        var programWithDelay = new ScheduledProgram("backup", ["-v"], "guest", 5);

        Assert.Equal(("backup", 0, "root"), (program.Name, program.Params.Count, program.User));
        Assert.IsAssignableFrom<Program>(programWithDelay);
        Assert.Equal(
            ["name", "params", "user", "delay"],
            ScheduledProgram.StructType.Fields.Select(field => field.Name)
        );
        Assert.Equal(["-v"], programWithDelay.Params);
        Assert.Equal(("guest", 5u), (programWithDelay.User, programWithDelay.Delay));
    }

    [Fact]
    public void should_apply_only_the_changes_of_an_overlay()
    {
        var overlay = new SettingsOverlay(
            greeting: "hi",
            levels: new Dictionary<Level, Signal> { [Level.Warning] = Signal.Hang },
            lineLimits: new LineLimitsOverlay(tagsPerLine: 4u)
        );

        var settings = overlay.Apply(new Settings());

        Assert.Equal(("tool", "hi"), (settings.Name, settings.Greeting));
        Assert.Equal(
            new Dictionary<Level, Signal>
            {
                [Level.Error] = Signal.Kill,
                [Level.Warning] = Signal.Hang,
            },
            settings.Levels
        );
        Assert.Equal(
            (256u, (uint?)4u),
            (settings.LineLimits!.TextPerLine, settings.LineLimits.TagsPerLine)
        );
    }

    [Fact]
    public void should_clear_a_nullable_struct_an_overlay_sets_to_null()
    {
        var original = new SettingsOverlay(lineLimits: new LineLimitsOverlay()).Apply(
            new Settings()
        );

        var settings = new SettingsOverlay(
            lineLimits: new Optional<LineLimitsOverlay?>(null)
        ).Apply(original);

        Assert.NotNull(original.LineLimits);
        Assert.Null(settings.LineLimits);
    }
}

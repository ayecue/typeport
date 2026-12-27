using Typeport.Typedef.Core.Tags;
using Typeport.Typedef.Core.Tests.Declarations;
using Xunit;

namespace Typeport.Tests.Typedef;

public class MetadataTests
{
    [Fact]
    public void should_find_the_setting_field_by_its_exact_tag()
    {
        var fields = Settings.StructType.Fields;
        var field = FieldType.FindByTag(fields, "setting");
        Assert.NotNull(field);
        Assert.Equal("name", field.Name);
        Assert.Null(FieldType.FindByTag(fields, "Setting"));
        var key = Assert.IsType<string>(Tag.Find(field.Tags, "setting")?.Value);
        Assert.Equal("tool.name", key);
        var value = Assert.IsType<string>(field.Get(new Settings()));
        Assert.Equal("tool", value);

        if (Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE") is string folder)
        {
            Assert.Equal(key, File.ReadAllText(Path.Combine(folder, "setting.txt")));
            File.WriteAllText(Path.Combine(folder, "default.txt"), value);
        }
    }
}

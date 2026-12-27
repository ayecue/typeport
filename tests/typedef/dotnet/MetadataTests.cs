using Typeport.Typedef.Core.Tags;
using Typeport.Typedef.TestSupport.Declarations;
using Xunit;

namespace Typeport.Tests.Typedef;

public class MetadataTests
{
    [Fact]
    public void should_find_the_setting_field_by_its_exact_tag()
    {
        var vector = TypedefVectorLoader.Load().Metadata;
        var fields = Settings.StructType.Fields;
        var field = FieldType.FindByTag(fields, vector.Tag);
        Assert.NotNull(field);
        Assert.Equal(vector.ExpectedField, field.Name);
        Assert.Null(FieldType.FindByTag(fields, vector.WrongCaseTag));
        var key = Assert.IsType<string>(Tag.Find(field.Tags, vector.Tag)?.Value);
        Assert.Equal(vector.ExpectedValue, key);
        var value = Assert.IsType<string>(field.Get(new Settings()));
        Assert.Equal(vector.ExpectedDefault, value);

        if (Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE") is string folder)
        {
            Assert.Equal(key, File.ReadAllText(Path.Combine(folder, "setting.txt")));
            File.WriteAllText(Path.Combine(folder, "default.txt"), value);
        }
    }
}

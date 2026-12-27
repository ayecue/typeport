using Typeport.Typecast.Json.Read;
using Typeport.Typecast.TestSupport.Json.FillSchema;
using FillTask = Typeport.Typecast.TestSupport.Json.FillSchema.Task;

namespace Typeport.Typecast.Json.Tests;

public class FillTest
{
    [Fact]
    public void should_fill_mandatory_fields_absent_from_json()
    {
        var result = TaskCodec.Read(JsonReader.Parse("{\"client\":\"root\",\"level\":\"High\"}"));

        Assert.Equal("root", result.Client);
        Assert.Equal(Level.High, result.Level);
        Assert.Equal("root", result.Owner);
        Assert.Equal(2, result.Priority);
        Assert.Equal(3, result.Retries);
    }
}

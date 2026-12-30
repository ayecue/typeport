using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typecast.TestSupport.Binary.FillSchema;
using FillTask = Typeport.Typecast.TestSupport.Binary.FillSchema.Task;

namespace Typeport.Typecast.Binary.Tests;

public class FillTest
{
    [Fact]
    public void should_fill_fields_an_older_minor_did_not_write()
    {
        var value = new FillTask("root", Level.High, true, "ignored", 9, 9, 9);
        var writer = new BinaryWriter { Minor = 0 };

        TaskCodec.Write(writer, value);

        var reader = new BinaryReader(writer.ToArray()) { Minor = 0 };
        var result = TaskCodec.Read(reader);

        Assert.Equal("root", result.Owner);
        Assert.Equal(2, result.Priority);
        Assert.Equal(3, result.Retries);
        reader.VerifyEnd();
    }

    [Theory]
    [InlineData(true, 8)]
    [InlineData(false, 5)]
    public void should_map_both_bool_values(bool isUrgent, byte effort)
    {
        var writer = new BinaryWriter { Minor = 0 };

        TaskCodec.Write(writer, new FillTask("root", Level.Low, isUrgent, "ignored", 9, 9, 9));

        var result = TaskCodec.Read(new BinaryReader(writer.ToArray()) { Minor = 0 });

        Assert.Equal(effort, result.Effort);
    }
}

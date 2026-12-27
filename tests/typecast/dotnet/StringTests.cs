using Typeport.Typecast.Binary.Tests.Strings;
using Typeport.Typedef.Core.Validation;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Tests.Typecast;

public class StringTests
{
    [Theory]
    [InlineData("limit", "東🙂a", null)]
    [InlineData("bom", "\ufeff🙂", null)]
    [InlineData("empty", "", Requirement.MinLength)]
    [InlineData("long", "東東東", Requirement.MaxLength)]
    [InlineData("newline", "\n", Requirement.Pattern)]
    public void should_validate_utf16_fields_by_utf8_length_and_pattern(
        string name,
        string body,
        Requirement? failure
    )
    {
        var value = new TextSample(
            "é",
            body,
            new Dictionary<string, IReadOnlyList<string>> { ["東"] = ["🙂"] },
            [null, "λ"],
            "Z"
        );
        var writer = new BinaryWriter();
        TextSampleCodec.Write(writer, value);
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");
        var bytes =
            folder == null
                ? writer.ToArray()
                : File.ReadAllBytes(Path.Combine(folder, $"{name}.bin"));
        Assert.Equal(writer.ToArray(), bytes);

        var reader = new BinaryReader(bytes);
        var sample = TextSampleCodec.Read(reader);
        reader.VerifyEnd();
        Assert.Equal((value.Title, body, value.Suffix), (sample.Title, sample.Body, sample.Suffix));
        Assert.Single(sample.Labels);
        Assert.Equal(value.Labels["東"], sample.Labels["東"]);
        Assert.Equal(value.Lines, sample.Lines);

        var validator = new BinaryReader(bytes) { Validates = true };
        if (failure.HasValue)
        {
            var error = Assert.Throws<ValidationException>(() => TextSampleCodec.Read(validator));
            Assert.Equal(failure.Value, error.Requirement);
            Assert.Equal<uint>([1], error.Path);
        }
        else
        {
            Assert.Equal(body, TextSampleCodec.Read(validator).Body);
            validator.VerifyEnd();
        }

        if (folder != null)
            File.WriteAllBytes(Path.Combine(folder, $"{name}.dotnet.bin"), writer.ToArray());
    }
}

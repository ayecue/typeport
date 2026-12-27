using Typeport.Typecast.TestSupport.Binary.Strings;
using Typeport.Typedef.Core.Validation;
using Xunit;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Tests.Typecast;

public class StringTests
{
    private static Requirement? ParseRequirement(string? name) =>
        name switch
        {
            null => null,
            "minLength" => Requirement.MinLength,
            "maxLength" => Requirement.MaxLength,
            "pattern" => Requirement.Pattern,
            _ => throw new ArgumentException($"Unknown requirement: {name}"),
        };

    [Fact]
    public void should_validate_utf16_fields_by_utf8_length_and_pattern()
    {
        var folder = Environment.GetEnvironmentVariable("TYPEPORT_EXCHANGE");

        foreach (var entry in TypecastVectorLoader.Load().Strings)
        {
            var failure = ParseRequirement(entry.Failure);
            var value = new TextSample(
                "é",
                entry.Body,
                new Dictionary<string, IReadOnlyList<string>> { ["東"] = ["🙂"] },
                [null, "λ"],
                "Z"
            );
            var writer = new BinaryWriter();
            TextSampleCodec.Write(writer, value);
            var bytes =
                folder == null
                    ? writer.ToArray()
                    : File.ReadAllBytes(Path.Combine(folder, $"{entry.Name}.bin"));
            Assert.Equal(writer.ToArray(), bytes);

            var reader = new BinaryReader(bytes);
            var sample = TextSampleCodec.Read(reader);
            reader.VerifyEnd();
            Assert.Equal(
                (value.Title, entry.Body, value.Suffix),
                (sample.Title, sample.Body, sample.Suffix)
            );
            Assert.Single(sample.Labels);
            Assert.Equal(value.Labels["東"], sample.Labels["東"]);
            Assert.Equal(value.Lines, sample.Lines);

            var validator = new BinaryReader(bytes) { Validates = true };
            if (failure.HasValue)
            {
                var error = Assert.Throws<ValidationException>(() =>
                    TextSampleCodec.Read(validator)
                );
                Assert.Equal(failure.Value, error.Requirement);
                Assert.Equal<uint>([1], error.Path);
            }
            else
            {
                Assert.Equal(entry.Body, TextSampleCodec.Read(validator).Body);
                validator.VerifyEnd();
            }

            if (folder != null)
                File.WriteAllBytes(
                    Path.Combine(folder, $"{entry.Name}.dotnet.bin"),
                    writer.ToArray()
                );
        }
    }
}

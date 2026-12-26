using System.Text;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Tests.Strings;
using Typeport.Typedef.Core.Validation;
using static Typeport.Typecast.Binary.Tests.Support.BinaryCodecFixture;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Tests;

public class StringTests
{
    [Fact]
    public void ShouldBoundStringEncoding()
    {
        foreach (var text in new[] { "a", "漢", "🙂", new string('a', 4096) })
        {
            foreach (
                var encode in new Action<BinaryWriter>[]
                {
                    w => w.WriteString(text),
                    w => w.WriteUtf16Le(text),
                    w => w.WriteValidatedString(text, 0, int.MaxValue, null),
                    w => w.WriteValidatedUtf16Le(text, 0, int.MaxValue, null),
                }
            )
            {
                var writer = new BinaryWriter();
                encode(writer);
                Assert.Equal(writer.ToArray(), BinaryWriter.EncodeBounded(writer.Size, encode));
                Assert.Null(BinaryWriter.EncodeBounded(writer.Size - 1, encode));
                Assert.Null(BinaryWriter.EncodeBounded(0, encode));
            }
        }
        Assert.Throws<EncoderFallbackException>(() =>
            BinaryWriter.EncodeBounded(8, w => w.WriteString("\ud800"))
        );
    }

    [Fact]
    public void ShouldLimitValidatedStringAllocation()
    {
        var text = new string('x', 1_000_000);
        var before = GC.GetAllocatedBytesForCurrentThread();
        var result = BinaryWriter.EncodeBounded(
            80,
            writer =>
            {
                writer.Validate(true);
                writer.WriteValidatedString(text, 0, int.MaxValue, null);
            }
        );
        var allocated = GC.GetAllocatedBytesForCurrentThread() - before;
        Assert.Null(result);
        Assert.True(allocated < 64 * 1024);
    }

    [Fact]
    public void ShouldSelectEachEncodingIndependently()
    {
        var sample = new TextSample(
            "é",
            "\ufeff🙂",
            new Dictionary<string, IReadOnlyList<string>> { ["東"] = ["é"] },
            [null, "A"],
            "Z"
        );
        byte[] bytes =
        [
            2,
            0xc3,
            0xa9,
            6,
            0xff,
            0xfe,
            0x3d,
            0xd8,
            0x42,
            0xde,
            1,
            2,
            0x71,
            0x67,
            1,
            2,
            0xc3,
            0xa9,
            2,
            0,
            1,
            2,
            65,
            0,
            1,
            90,
        ];
        Assert.Equal(bytes, Encode(writer => TextSampleCodec.Write(writer, sample)));
        var reader = new BinaryReader(bytes) { Validates = true };
        var decodedSample = TextSampleCodec.Read(reader);
        reader.VerifyEnd();
        Assert.Equal(
            (sample.Title, sample.Body, sample.Suffix),
            (decodedSample.Title, decodedSample.Body, decodedSample.Suffix)
        );
        Assert.Equal(sample.Labels["東"], decodedSample.Labels["東"]);
        Assert.Equal(sample.Lines, decodedSample.Lines);
    }

    [Fact]
    public void ShouldValidateUtf8LengthAndPatternAfterTranscoding()
    {
        static TextSample Read(string body)
        {
            var sample = new TextSample(
                "",
                body,
                new Dictionary<string, IReadOnlyList<string>>(),
                [],
                ""
            );
            var bytes = Encode(writer => TextSampleCodec.Write(writer, sample));
            return TextSampleCodec.Read(new BinaryReader(bytes) { Validates = true });
        }
        Assert.Equal("12345678", Read("12345678").Body);
        Assert.Throws<ValidationException>(() => Read("東東東"));
        Assert.Throws<ValidationException>(() => Read("\n"));
    }

    [Fact]
    public void ShouldRejectMalformedUtf16WithoutValidation()
    {
        byte[][] malformed =
        [
            [1, 0],
            [2, 0],
            [2, 0, 0xd8],
            [2, 0, 0xdc],
            [4, 0, 0xd8, 65, 0],
        ];
        foreach (var bytes in malformed)
        {
            Assert.Throws<DecodeException>(() => new BinaryReader(bytes).ReadUtf16Le());
        }
        Assert.Throws<EncoderFallbackException>(() =>
            Encode(writer => writer.WriteUtf16Le("\ud800"))
        );
    }
}

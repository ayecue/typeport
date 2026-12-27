using System.Text;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.TestSupport.Binary.Strings;
using Typeport.Typedef.Core.Validation;
using static Typeport.Typecast.TestSupport.Support.BinaryCodecFixture;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Tests;

public class StringTests
{
    [Fact]
    public void should_reuse_the_output_buffer_for_utf8_strings()
    {
        var text = new string('東', 100_000);
        var writer = new BinaryWriter();
        writer.WriteString(text);
        var expected = writer.ToArray();
        writer.Reset();
        writer.Validate(true);
        var before = GC.GetAllocatedBytesForCurrentThread();
        writer.WriteString(text);
        writer.Reset();
        writer.WriteValidatedString(text, 300_000, 300_000, null);
        var allocated = GC.GetAllocatedBytesForCurrentThread() - before;
        Assert.True(allocated < 64 * 1024);
        Assert.Equal(expected, writer.ToArray());
    }

    [Fact]
    public void should_leave_the_buffer_unchanged_after_invalid_text()
    {
        var writer = new BinaryWriter();
        writer.WriteByte(17);
        writer.Validate(true);
        writer.Enter(4);
        var buffer = writer.Buffer;
        var original = (byte[])buffer.Clone();
        Assert.Throws<EncoderFallbackException>(() => writer.WriteString("\ud800"));
        Assert.Throws<EncoderFallbackException>(() =>
            writer.WriteValidatedString("abc\udfff", 1, 10, null)
        );
        Assert.Throws<ValidationException>(() => writer.WriteValidatedString("東", 1, 2, null));
        Assert.Same(buffer, writer.Buffer);
        Assert.Equal(original, writer.Buffer);
        writer.WriteValidatedString("é", 2, 2, null);
        Assert.Equal(new byte[] { 17, 2, 195, 169 }, writer.ToArray());
    }

    [Fact]
    public void should_check_the_utf8_pattern_before_writing_any_bytes()
    {
        // One accepting state loops on class 0. A newline has no transition.
        var table = new byte[10 + 256 + 4 + 2 + 2 + 1];
        table[2] = 1;
        table[6] = 1;
        table[10 + '\n'] = 1;
        table[^1] = 1;
        var pattern = Pattern.Decode(Convert.ToBase64String(table));
        var writer = new BinaryWriter();
        writer.Validate(true);
        writer.Enter(4);
        writer.WriteByte(17);
        var buffer = writer.Buffer;
        var original = (byte[])buffer.Clone();

        var error = Assert.Throws<ValidationException>(() =>
            writer.WriteValidatedString("é\n", 1, 8, pattern)
        );
        Assert.Equal(Requirement.Pattern, error.Requirement);
        Assert.Equal([4u], error.Path);
        Assert.Equal(1, writer.Size);
        Assert.Same(buffer, writer.Buffer);
        Assert.Equal(original, writer.Buffer);
        writer.WriteValidatedString("é", 2, 2, pattern);
        Assert.Equal(new byte[] { 17, 2, 195, 169 }, writer.ToArray());
    }

    [Fact]
    public void should_bound_string_encoding()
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
    public void should_limit_validated_string_allocation()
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
    public void should_select_each_encoding_independently()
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
    public void should_validate_utf8_length_and_pattern_after_transcoding()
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
    public void should_reject_malformed_utf16_without_validation()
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

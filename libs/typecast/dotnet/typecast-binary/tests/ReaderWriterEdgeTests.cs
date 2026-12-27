using Typeport.Typecast.Binary.Errors;
using Typeport.Typedef.Core.Validation;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Tests;

public class ReaderWriterEdgeTests
{
    [Fact]
    public void should_validate_flags_booleans_chars_and_integer_overflows()
    {
        var writer = new BinaryWriter();
        writer.WriteByte(0b101);
        writer.WriteBool(false);
        writer.WriteBool(true);
        writer.WriteChar('Z');
        writer.WriteChar(0x1F600);
        writer.WriteI8(-128);
        writer.WriteI16(short.MinValue);
        writer.WriteU16(ushort.MaxValue);
        writer.WriteI32(int.MinValue);
        writer.WriteU32(uint.MaxValue);
        writer.WriteI64(long.MinValue);
        writer.WriteU64(ulong.MaxValue);
        writer.WriteFixed32(0xDEAD_BEEFu);
        writer.WriteFixed64(0x0123_4567_89AB_CDEFul);

        var reader = new BinaryReader(writer.ToArray());
        Assert.Equal((byte)0b101, reader.ReadFlags(0b111));
        Assert.False(reader.ReadBool());
        Assert.True(reader.ReadBool());
        Assert.Equal((int)'Z', reader.ReadChar());
        Assert.Equal(0x1F600, reader.ReadChar());
        Assert.Equal((sbyte)-128, reader.ReadI8());
        Assert.Equal(short.MinValue, reader.ReadI16());
        Assert.Equal(ushort.MaxValue, reader.ReadU16());
        Assert.Equal(int.MinValue, reader.ReadI32());
        Assert.Equal(uint.MaxValue, reader.ReadU32());
        Assert.Equal(long.MinValue, reader.ReadI64());
        Assert.Equal(ulong.MaxValue, reader.ReadU64());
        Assert.Equal(0xDEAD_BEEFu, reader.ReadFixed32());
        Assert.Equal(0x0123_4567_89AB_CDEFul, reader.ReadFixed64());
        reader.VerifyEnd();

        Assert.Throws<DecodeException>(() => new BinaryReader([0b1000]).ReadFlags(0b0111));
        Assert.Throws<DecodeException>(() => new BinaryReader([2]).ReadBool());
        Assert.Throws<DecodeException>(() =>
            new BinaryReader([
                0xFF,
                0xFF,
                0xFF,
                0xFF,
                0xFF,
                0xFF,
                0xFF,
                0xFF,
                0xFF,
                0x02,
            ]).ReadVaruint()
        );
        Assert.Throws<DecodeException>(() =>
            new BinaryReader([
                0x80,
                0x80,
                0x80,
                0x80,
                0x80,
                0x80,
                0x80,
                0x80,
                0x80,
                0x80,
                0x01,
            ]).ReadVaruint()
        );

        var big = new BinaryWriter();
        big.WriteU32(0x1_0000);
        Assert.Throws<DecodeException>(() => new BinaryReader(big.ToArray()).ReadU16());

        var badChar = new BinaryWriter();
        badChar.WriteVaruint(0xD800);
        Assert.Throws<DecodeException>(() => new BinaryReader(badChar.ToArray()).ReadChar());

        var aboveUnicode = new BinaryWriter();
        aboveUnicode.WriteVaruint(0x11_0000);
        Assert.Throws<DecodeException>(() => new BinaryReader(aboveUnicode.ToArray()).ReadChar());

        // Invalid UTF-8 & odd/surrogate UTF-16LE
        Assert.Throws<DecodeException>(() => new BinaryReader([2, 0xFF, 0xFE]).ReadString());
        Assert.Throws<DecodeException>(() => new BinaryReader([3, 0x41, 0x00, 0x42]).ReadUtf16Le());
        Assert.Throws<DecodeException>(() => new BinaryReader([2, 0x00, 0xD8]).ReadUtf16Le());
    }

    [Fact]
    public void should_finish_multibyte_lengths_bound_encoding_and_validate_ranges()
    {
        foreach (var size in new[] { 0, 1, 127, 128, 300, 16_384 })
        {
            var writer = new BinaryWriter(4);
            writer.WriteByte(0);
            var payload = Enumerable.Range(0, size).Select(i => (byte)(i & 0xFF)).ToArray();
            writer.WriteRaw(payload);
            writer.FinishLength(0);

            var reader = new BinaryReader(writer.ToArray());
            Assert.Equal(size, reader.ReadLength());
            Assert.Equal(payload, reader.TakeAll());
            reader.VerifyEnd();
        }

        Assert.Throws<ArgumentOutOfRangeException>(() => BinaryWriter.EncodeBounded(-1, _ => { }));
        var bounded = BinaryWriter.EncodeBounded(4, w => w.WriteU32(42));
        Assert.NotNull(bounded);
        Assert.Null(BinaryWriter.EncodeBounded(2, w => w.WriteRaw([1, 2, 3])));

        var w2 = new BinaryWriter();
        Assert.Throws<ArgumentOutOfRangeException>(() => w2.WriteChar(0xD800));
        Assert.Throws<ArgumentOutOfRangeException>(() => w2.WriteChar(0x11_0000));

        w2.WriteRaw([1, 2, 3, 4]);
        w2.Truncate(2);
        Assert.Equal(new byte[] { 1, 2 }, w2.ToArray());
        w2.Reset();
        Assert.Empty(w2.ToArray());

        // ValidateRange including NaN
        var validating = new BinaryReader([]) { Validates = true };
        Assert.Throws<ValidationException>(() => validating.ValidateRange(double.NaN, 0.0, 1.0));
        Assert.Throws<ValidationException>(() => validating.ValidateRange(5, 0, 3));
        Assert.Equal(2, validating.ValidateRange(2, 0, 3));

        // EncodeException formatting
        var ex = new EncodeException(EncodeFailure.Unavailable, "missing in minor 0");
        Assert.Equal(EncodeFailure.Unavailable, ex.Failure);
        Assert.Contains("missing in minor 0", ex.Message);
    }
}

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
            new BinaryReader([0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]).ReadVaruint()
        );
        Assert.Throws<DecodeException>(() => new BinaryReader([0x80, 0x00]).ReadVaruint());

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
        Assert.Throws<DecodeException>(() => new BinaryReader([1, 0x00, 0xD8]).ReadUtf16Le());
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

    [Fact]
    public void should_round_trip_prefix_varint_boundaries_and_reject_non_canonical_encodings()
    {
        (ulong value, int len)[] boundaries =
        [
            (0ul, 1),
            ((1ul << 7) - 1, 1),
            (1ul << 7, 2),
            ((1ul << 14) - 1, 2),
            (1ul << 14, 3),
            ((1ul << 21) - 1, 3),
            (1ul << 21, 4),
            ((1ul << 28) - 1, 4),
            (1ul << 28, 5),
            ((1ul << 35) - 1, 5),
            (1ul << 35, 6),
            ((1ul << 42) - 1, 6),
            (1ul << 42, 7),
            ((1ul << 49) - 1, 7),
            (1ul << 49, 8),
            ((1ul << 56) - 1, 8),
            (1ul << 56, 9),
            (ulong.MaxValue, 9),
        ];

        foreach (var (value, expectedLen) in boundaries)
        {
            var writer = new BinaryWriter();
            writer.WriteU64(value);
            var bytes = writer.ToArray();
            Assert.Equal(expectedLen, bytes.Length);
            var reader = new BinaryReader(bytes);
            Assert.Equal(value, reader.ReadU64());
            reader.VerifyEnd();
        }

        byte[][] overlongs =
        [
            [0x80, 0x00],
            [0xC0, 0x00, 0x00],
            [0xE0, 0x00, 0x00, 0x00],
            [0xF0, 0x00, 0x00, 0x00, 0x00],
            [0xF8, 0x00, 0x00, 0x00, 0x00, 0x00],
            [0xFC, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            [0xFE, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            [0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        ];
        foreach (var bytes in overlongs)
        {
            Assert.Throws<DecodeException>(() => new BinaryReader(bytes).ReadU64());
        }
    }

    [Fact]
    public void should_round_trip_packed_lists_canonical_flags_and_bulk_primitive_lists()
    {
        var w = new BinaryWriter();
        w.WriteBoolList([true, false, true, true, false, false, false, false, true]);
        w.WriteNullableBoolList([null, false, true, null, true]);
        w.WritePresenceBits<int>([1, null, 2, null, null, 3]);
        var packedBytes = w.ToArray();
        Assert.Equal(new byte[] { 0x0D, 0x01, 0x38, 0x03, 0x25 }, packedBytes);

        var r = new BinaryReader(packedBytes);
        Assert.Equal(
            [true, false, true, true, false, false, false, false, true],
            r.ReadBoolList(9)
        );
        Assert.Equal([null, false, true, null, true], r.ReadNullableBoolList(5));
        Assert.Equal(new byte[] { 0x25 }, r.ReadPresenceBits(6));
        r.VerifyEnd();

        Assert.Throws<DecodeException>(() => new BinaryReader([0b1000]).ReadBoolList(3));
        Assert.Throws<DecodeException>(() => new BinaryReader([0b01]).ReadNullableBoolList(1));
        Assert.Throws<DecodeException>(() => new BinaryReader([0b0100]).ReadNullableBoolList(1));
        Assert.Throws<DecodeException>(() => new BinaryReader([0b10]).ReadPresenceBits(1));

        Assert.Equal((byte)0, new BinaryReader([0b00]).ReadFlagsChecked(0b11, 0b01));
        Assert.Equal((byte)1, new BinaryReader([0b01]).ReadFlagsChecked(0b11, 0b01));
        Assert.Equal((byte)3, new BinaryReader([0b11]).ReadFlagsChecked(0b11, 0b01));
        Assert.Throws<DecodeException>(() => new BinaryReader([0b10]).ReadFlagsChecked(0b11, 0b01));

        List<byte> u8s = [0, 1, 127, 255];
        List<sbyte> i8s = [-128, -1, 0, 127];
        List<float> f32s = [-0.5f, 0f, 1.25f, 3.5f];
        List<double> f64s = [-1e100, 0.0, 0.125, Math.PI];
        List<uint> fix32s = [0u, 1u, 0x1234_5678u, uint.MaxValue];
        List<ulong> fix64s = [0ul, 1ul, 0x0123_4567_89AB_CDEFul, ulong.MaxValue];

        var bulk = new BinaryWriter();
        bulk.WriteU8List(u8s);
        bulk.WriteI8List(i8s);
        bulk.WriteF32List(f32s);
        bulk.WriteF64List(f64s);
        bulk.WriteFixed32List(fix32s);
        bulk.WriteFixed64List(fix64s);

        var scalar = new BinaryWriter();
        foreach (var v in u8s)
            scalar.WriteU8(v);
        foreach (var v in i8s)
            scalar.WriteI8(v);
        foreach (var v in f32s)
            scalar.WriteF32(v);
        foreach (var v in f64s)
            scalar.WriteF64(v);
        foreach (var v in fix32s)
            scalar.WriteFixed32(v);
        foreach (var v in fix64s)
            scalar.WriteFixed64(v);

        Assert.Equal(scalar.ToArray(), bulk.ToArray());

        var br = new BinaryReader(bulk.ToArray());
        Assert.Equal(u8s, br.ReadU8List(u8s.Count));
        Assert.Equal(i8s, br.ReadI8List(i8s.Count));
        Assert.Equal(f32s, br.ReadF32List(f32s.Count));
        Assert.Equal(f64s, br.ReadF64List(f64s.Count));
        Assert.Equal(fix32s, br.ReadFixed32List(fix32s.Count));
        Assert.Equal(fix64s, br.ReadFixed64List(fix64s.Count));
        br.VerifyEnd();

        Assert.Throws<DecodeException>(() => new BinaryReader([1, 2]).ReadFixed32List(1));
        Assert.Throws<DecodeException>(() => new BinaryReader([1, 2, 3]).ReadF64List(1));
    }
}

using Typeport.Duplex.IO.Http;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;

namespace Typeport.Duplex.Tests;

public sealed class RecordBoundaryTests
{
    [Theory]
    [InlineData(0UL, 1)]
    [InlineData(1UL, 1)]
    [InlineData(127UL, 1)]
    [InlineData(128UL, 2)]
    [InlineData(16383UL, 2)]
    [InlineData(16384UL, 3)]
    [InlineData(2097151UL, 3)]
    [InlineData(2097152UL, 4)]
    [InlineData(268435455UL, 4)]
    [InlineData(268435456UL, 5)]
    [InlineData(9223372036854775807UL, 9)]
    [InlineData(ulong.MaxValue, 9)]
    public void should_measure_varuint_prefix_length_at_bit_boundaries(ulong value, int size)
    {
        Assert.Equal(size, Records.Measure(value));
    }

    [Fact]
    public void should_expose_record_length_constants()
    {
        Assert.Equal(64 * 1024 * 1024, Records.MaxLength);
        Assert.Equal(16 * 1024 * 1024, Records.DefaultLimit);
    }

    [Theory]
    [InlineData(-100, null, 0)]
    [InlineData(0, null, 0)]
    [InlineData(1, null, 0)]
    [InlineData(2, 128UL, 0)]
    [InlineData(3, 128UL, 0)]
    [InlineData(4, 128UL, 1)]
    [InlineData(int.MaxValue, null, Records.MaxLength)]
    [InlineData(int.MaxValue, ulong.MaxValue, Records.MaxLength - 9)]
    public void should_compute_capacity_at_sequence_and_clamp_boundaries(
        int available,
        ulong? sequence,
        int capacity
    )
    {
        Assert.Equal(capacity, Records.GetCapacity(available, sequence));
    }

    [Fact]
    public void should_reject_zero_sequence_and_empty_batch_on_encode()
    {
        Assert.Throws<InvalidDataException>(() => Records.Encode(new byte[] { 1 }, 0));
        Assert.Throws<InvalidDataException>(() => Records.Encode(Array.Empty<byte>()));
        Assert.Throws<InvalidDataException>(() => Records.Encode(Array.Empty<byte>(), 5));
    }

    [Fact]
    public void should_roundtrip_post_batch_over_input_array()
    {
        byte[] batch = [10, 20, 30, 40];
        var recordBytes = Records.Encode(batch);

        var segment = Records.ReadBatch(recordBytes, 0, recordBytes.Length);

        Assert.Same(recordBytes, segment.Array);
        Assert.Equal(batch, segment.ToArray());
    }

    [Fact]
    public void should_include_sequence_prefix_in_decoded_payload_of_sequenced_record()
    {
        byte[] batch = [7, 8, 9];
        var recordBytes = Records.Encode(batch, 300);

        var segment = Records.ReadBatch(recordBytes, 0, recordBytes.Length);
        var payload = segment.ToArray();

        Assert.Equal(batch.Length + 2, payload.Length);
        Assert.Equal(new byte[] { 0xac, 0x04 }, payload[..2]);
        Assert.Equal(batch, payload[2..]);
    }

    [Fact]
    public void should_honor_offset_and_end_window_in_read_batch()
    {
        byte[] batch = [3, 4, 5];
        var recordBytes = Records.Encode(batch);
        var buffer = new byte[recordBytes.Length + 4];
        Array.Fill(buffer, (byte)0xff);
        Array.Copy(recordBytes, 0, buffer, 2, recordBytes.Length);

        var segment = Records.ReadBatch(buffer, 2, 2 + recordBytes.Length);

        Assert.Same(buffer, segment.Array);
        Assert.Equal(batch, segment.ToArray());
    }

    [Theory]
    [InlineData(new byte[] { 0 })]
    [InlineData(new byte[] { 5, 1, 2 })]
    public void should_reject_empty_or_truncated_record_without_inner_exception(byte[] body)
    {
        var error = Assert.Throws<InvalidDataException>(() =>
            Records.ReadBatch(body, 0, body.Length)
        );

        Assert.Null(error.InnerException);
    }

    [Fact]
    public void should_wrap_oversized_header_in_invalid_post_record_exception()
    {
        var header = LengthEnvelope.Instance.CreateHeader(Records.MaxLength + 1);

        var error = Assert.Throws<InvalidDataException>(() =>
            Records.ReadBatch(header, 0, header.Length)
        );

        Assert.Equal("Invalid POST record", error.Message);
        var inner = Assert.IsType<StreamException>(error.InnerException);
        Assert.Equal(
            $"a record of {Records.MaxLength + 1} bytes is longer than {Records.MaxLength}",
            inner.Message
        );
    }

    [Fact]
    public void should_wrap_unterminated_length_header_in_stream_exception_inner()
    {
        byte[] header = [0xf0, 0x00, 0x00, 0x00, 0x02];

        var error = Assert.Throws<InvalidDataException>(() =>
            Records.ReadBatch(header, 0, header.Length)
        );

        Assert.Equal("Invalid POST record", error.Message);
        var inner = Assert.IsType<StreamException>(error.InnerException);
        Assert.Equal("a record header exceeds 4 bytes", inner.Message);
        Assert.Equal(4, LengthEnvelope.Instance.MaxHeaderBytes);
    }
}

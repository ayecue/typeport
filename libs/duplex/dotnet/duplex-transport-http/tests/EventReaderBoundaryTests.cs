using System.Text;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests;

public sealed class EventReaderBoundaryTests
{
    [Theory]
    [InlineData(0)]
    [InlineData(-1)]
    [InlineData(Records.MaxLength + 1)]
    public void should_reject_out_of_range_event_limit(int limit)
    {
        var error = Assert.Throws<ArgumentOutOfRangeException>(() => new EventReader(limit));

        Assert.Equal("limit", error.ParamName);
    }

    [Fact]
    public void should_accept_maximum_record_limit()
    {
        var reader = new EventReader(Records.MaxLength);

        reader.Finish();
    }

    [Fact]
    public void should_encode_only_the_array_segment_slice_and_read_it_back()
    {
        byte[] source = [99, 98, 10, 20, 30, 99];
        var segment = new ArraySegment<byte>(source, 2, 3);

        var payloadBytes = EventReader.Encode(12, segment);
        var text = Encoding.UTF8.GetString(payloadBytes);

        Assert.Equal("id: 12\ndata: ChQe\n\n", text);
        var reader = new EventReader(16);
        var item = Assert.Single(reader.Read(payloadBytes, payloadBytes.Length));
        reader.Finish();

        Assert.Equal(12UL, item.Sequence);
        Assert.Equal(new byte[] { 10, 20, 30 }, item.Batch);
    }

    [Fact]
    public void should_read_multiple_crlf_events_separated_by_comments_in_one_call()
    {
        var input = Encoding.UTF8.GetBytes(
            ": first comment\r\nid: 3\r\ndata: AQ==\r\n\r\n"
                + ": second\r\nid: 9\r\ndata: AgM=\r\n\r\n"
                + "\r\n"
        );
        var reader = new EventReader(16);

        var items = reader.Read(input, input.Length).ToArray();
        reader.Finish();

        Assert.Equal(2, items.Length);
        Assert.Equal(3UL, items[0].Sequence);
        Assert.Equal(new byte[] { 1 }, items[0].Batch);
        Assert.Equal(9UL, items[1].Sequence);
        Assert.Equal(new byte[] { 2, 3 }, items[1].Batch);
    }

    [Fact]
    public void should_ignore_bytes_past_count()
    {
        var valid = Encoding.UTF8.GetBytes("id: 5\ndata: YQ==\n\n");
        var chunk = new byte[valid.Length + 12];
        Array.Fill(chunk, (byte)'x');
        Array.Copy(valid, chunk, valid.Length);
        var reader = new EventReader(16);

        var item = Assert.Single(reader.Read(chunk, valid.Length));
        reader.Finish();

        Assert.Equal(5UL, item.Sequence);
        Assert.Equal(new byte[] { 0x61 }, item.Batch);
    }

    [Fact]
    public void should_accept_data_before_id_field_order()
    {
        var reader = new EventReader(16);
        var input = Encoding.UTF8.GetBytes("data: YQ==\nid: 7\n\n");

        var item = Assert.Single(reader.Read(input, input.Length));
        reader.Finish();

        Assert.Equal(7UL, item.Sequence);
        Assert.Equal(new byte[] { 0x61 }, item.Batch);
    }

    [Theory]
    [InlineData("id: 1\nevent: notice\ndata: YQ==\n\n", "Invalid event field")]
    [InlineData("id: 1\ndata: YQ==\ndata: YQ==\n\n", "Invalid event field")]
    [InlineData("id: 1\ndata:\n\n", "Invalid event length")]
    [InlineData("id: -1\ndata: YQ==\n\n", "Invalid event ID")]
    [InlineData("id: +0\ndata: YQ==\n\n", "Invalid event ID")]
    public void should_reject_invalid_event_fields_with_specific_reason(
        string text,
        string expectedMessage
    )
    {
        var reader = new EventReader(16);
        var input = Encoding.UTF8.GetBytes(text);

        var error = Assert.Throws<InvalidDataException>(() =>
            reader.Read(input, input.Length).ToArray()
        );

        Assert.Equal(expectedMessage, error.Message);
    }

    [Theory]
    [InlineData("id: 1\ndata: Y Q==\n\n")]
    [InlineData("id: 1\ndata: YQ\t==\n\n")]
    public void should_reject_whitespace_inside_base64_value(string text)
    {
        var reader = new EventReader(16);
        var input = Encoding.UTF8.GetBytes(text);

        Assert.Throws<InvalidDataException>(() => reader.Read(input, input.Length).ToArray());
    }

    [Fact]
    public void should_trim_outer_spaces_and_tabs_around_base64_value()
    {
        var reader = new EventReader(16);
        var input = Encoding.UTF8.GetBytes("id: 1\ndata:  \tYQ== \t\n\n");

        var item = Assert.Single(reader.Read(input, input.Length));
        reader.Finish();

        Assert.Equal(new byte[] { 0x61 }, item.Batch);
    }

    [Fact]
    public void should_reject_base64_batch_longer_than_limit()
    {
        var reader = new EventReader(1);
        var input = Encoding.UTF8.GetBytes("id: 1\ndata: YWI=\n\n");

        var error = Assert.Throws<InvalidDataException>(() =>
            reader.Read(input, input.Length).ToArray()
        );

        Assert.Equal("Invalid event length", error.Message);
    }

    [Fact]
    public void should_wrap_invalid_utf8_in_invalid_data_exception()
    {
        var reader = new EventReader(16);
        byte[] input = [0xff, (byte)'\n'];

        var error = Assert.Throws<InvalidDataException>(() =>
            reader.Read(input, input.Length).ToArray()
        );

        Assert.Equal("Invalid UTF-8", error.Message);
        Assert.IsType<DecoderFallbackException>(error.InnerException);
    }

    [Fact]
    public void should_throw_truncated_on_partial_line_during_finish()
    {
        var reader = new EventReader(16);
        var input = Encoding.UTF8.GetBytes("id: 1");

        Assert.Empty(reader.Read(input, input.Length).ToArray());
        var error = Assert.Throws<InvalidDataException>(() => reader.Finish());

        Assert.Equal("Truncated event", error.Message);
    }
}

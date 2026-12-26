using System.Text;
using Typeport.Duplex.IO.Http;

namespace Typeport.Duplex.Tests;

public sealed class CodecTests
{
    [Theory]
    [InlineData(" +0 ", "0")]
    [InlineData(" +09007199254740993 ", "9007199254740993")]
    [InlineData("18446744073709551615", "18446744073709551615")]
    [InlineData("18446744073709551616", null)]
    [InlineData("-0", null)]
    [InlineData("0\0", null)]
    [InlineData("+", null)]
    [InlineData(null, null)]
    public void should_parse_decimal_without_rounding(string? value, string? expected)
    {
        var cursor = Headers.ParseCursor(value);
        Assert.Equal(expected, cursor.HasValue ? Headers.FormatCursor(cursor.Value) : null);
    }

    [Fact]
    public void should_validate_the_entire_id()
    {
        var id = Headers.CreateId();
        Assert.Equal(32, id.Length);
        Assert.Equal(id, Headers.ParseId(id.ToUpperInvariant()));
        Assert.Null(Headers.ParseId(id + "0"));
        Assert.Null(Headers.ParseId("g" + id[1..]));
    }

    [Fact]
    public void should_encode_and_read_split_varuints_and_heartbeat()
    {
        Assert.Equal(new byte[] { 2, 1, 7 }, Records.Encode([7], 1));
        Assert.Equal(new byte[] { 2, 7, 8 }, Records.Encode([7, 8]));
        var reader = new SequenceReader(150, true);
        var batch = new byte[128];
        byte[] wire = [0, .. Records.Encode(batch, ulong.MaxValue), 0];
        var value = Assert.Single(wire.SelectMany(b => reader.Read([b], 1)));
        reader.Finish();
        Assert.Equal(ulong.MaxValue, value.Sequence);
        Assert.Equal(batch, value.Batch);
        Assert.Equal(
            new ulong[] { 1, 2 },
            reader.Read([2, 1, 7, 2, 2, 8], 6).Select(r => r.Sequence)
        );
    }

    [Fact]
    public void should_reject_invalid_binary_input()
    {
        foreach (
            byte[] bytes in new byte[][]
            {
                [0],
                [1, 1],
                [2, 0, 9],
                [0x80],
                [3, 1, 1],
                [128, 128, 128, 128],
                [11, 255, 255, 255, 255, 255, 255, 255, 255, 255, 2, 1],
            }
        )
        {
            var reader = new SequenceReader(11, false);
            Assert.Throws<InvalidDataException>(() =>
            {
                reader.Read(bytes, bytes.Length).ToArray();
                reader.Finish();
            });
        }
        Assert.Throws<InvalidDataException>(() =>
            new SequenceReader(1, false).Read([2], 1).ToArray()
        );
    }

    [Fact]
    public void should_bound_capacity_at_varuint_boundaries()
    {
        foreach (
            var space in new[] { 0, 1, 2, 3, 127, 128, 129, 130, 16383, 16384, 16385, 16386, 16387 }
        )
        foreach (var sequence in new ulong?[] { null, 127, 128, ulong.MaxValue })
        {
            var capacity = Records.GetCapacity(space, sequence);
            if (capacity > 0)
                Assert.True(Records.Encode(new byte[capacity], sequence).Length <= space);
            Assert.True(Records.Encode(new byte[capacity + 1], sequence).Length > space);
        }
    }

    [Fact]
    public void should_read_split_utf8_events_with_comments()
    {
        var reader = new EventReader(2);
        var encoded = EventReader.Encode(ulong.MaxValue, new byte[] { 251, 255 });
        Assert.Equal("id: 18446744073709551615\ndata: +/8=\n\n", Encoding.UTF8.GetString(encoded));
        byte[] wire = [.. Encoding.UTF8.GetBytes(": open\r\n\r\n: alive\n\n"), .. encoded];
        var value = Assert.Single(wire.SelectMany(b => reader.Read([b], 1)));
        reader.Finish();
        Assert.Equal(ulong.MaxValue, value.Sequence);
        Assert.Equal(new byte[] { 251, 255 }, value.Batch);
    }

    [Theory]
    [InlineData("id: 0\ndata: YQ==\n\n")]
    [InlineData("id: 1\ndata: YWJj\n\n")]
    [InlineData("id: 1\ndata: !!==\n\n")]
    [InlineData("id: 1\nid: 2\ndata: YQ==\n\n")]
    [InlineData("id: 1\ndata: YQ==\n")]
    [InlineData("data: YQ==\n\n")]
    [InlineData(": oversized comment line that exceeds the limit")]
    public void should_reject_malformed_or_oversized_events(string text)
    {
        var reader = new EventReader(1);
        Assert.Throws<InvalidDataException>(() =>
        {
            reader.Read(Encoding.UTF8.GetBytes(text), text.Length).ToArray();
            reader.Finish();
        });
    }
}

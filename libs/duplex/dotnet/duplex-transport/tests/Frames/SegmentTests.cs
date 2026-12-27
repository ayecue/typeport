using Typeport.Duplex.Integration;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Frames;

public class SegmentTests
{
    [Fact]
    public void should_write_the_same_segment_with_typed_state_or_a_callback()
    {
        var writer = new BinaryWriter();
        var frames = new FrameEncoder(writer);
        frames.WriteSegment(
            FrameKind.ResponseItem,
            5,
            128u,
            static (value, w) => w.WriteU32(value)
        );
        frames.WriteSegment(FrameKind.ResponseItem, 5, w => w.WriteU32(128));

        byte[] item = [(byte)FrameKind.ResponseItem, 3, 5, 128, 1];
        Assert.Equal<byte>([.. item, .. item], writer.ToArray());
        Assert.Equal(item.Length, frames.LastFrameStart);
    }

    [Fact]
    public void should_roll_back_a_segment_when_the_callback_or_body_limit_fails()
    {
        var writer = new BinaryWriter();
        var frames = new FrameEncoder(writer);
        frames.WriteCancel(1);
        var prefix = writer.ToArray();
        var failure = new InvalidOperationException();
        var calls = 0;

        var error = Assert.Throws<InvalidOperationException>(() =>
            frames.WriteSegment(
                FrameKind.ResponseItem,
                2,
                failure,
                (cause, w) =>
                {
                    calls++;
                    w.WriteByte(3);
                    throw cause;
                }
            )
        );
        Assert.Same(failure, error);
        Assert.Equal(1, calls);
        Assert.Equal(prefix, writer.ToArray());
        Assert.Equal(0, frames.LastFrameStart);

        frames.Validate(true, 1);
        Assert.Throws<ChannelException>(() =>
            frames.WriteSegment(FrameKind.Failure, 2, 128u, static (value, w) => w.WriteU32(value))
        );
        Assert.Equal(prefix, writer.ToArray());
        Assert.Equal(0, frames.LastFrameStart);
        frames.WriteSegment(FrameKind.Failure, 2, 3u, static (value, w) => w.WriteU32(value));
        Assert.Equal<byte>([.. prefix, (byte)FrameKind.Failure, 3, 2, 0, 3], writer.ToArray());
    }
}

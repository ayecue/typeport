using Typeport.Duplex.Integration;
using static Typeport.Duplex.Tests.HeadSetup;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Frames;

public class HeadTests
{
    [Theory]
    [InlineData(MaxArrayLength - HeaderLength, MaxArrayLength)]
    [InlineData(MaxArrayLength - HeaderLength + 1, MaxArrayLength)]
    [InlineData(int.MaxValue - HeaderLength + 1, MaxArrayLength)]
    [InlineData(int.MaxValue, MaxArrayLength)]
    public void should_read_a_length_beyond_an_array(int declaredLength, int bufferLimit)
    {
        const uint Id = 5;
        var writer = new BinaryWriter();
        writer.WriteByte((byte)FrameKind.Cancel);
        writer.WriteLength(declaredLength);
        writer.WriteU32(Id);

        var head = FrameReader.ReadHead(new BinaryReader(writer.ToArray()))!.Value;

        Assert.Equal(FrameKind.Cancel, head.Kind);
        Assert.Equal((long)declaredLength + HeaderLength, head.Length);
        Assert.Equal(Id, head.Id);
        Assert.Equal(bufferLimit, head.GetBufferLimit());
    }

    [Fact]
    public void should_read_the_length_of_a_last_frame_from_its_bytes()
    {
        byte[] frame = [(byte)FrameKind.Cancel | FrameLayout.LastFrame, 5, 0];

        var head = FrameReader.ReadHead(new BinaryReader(frame))!.Value;

        Assert.Equal(frame.Length, head.Length);
        Assert.Equal(frame.Length, head.GetBufferLimit());
    }

    [Theory]
    [InlineData((byte)FrameKind.Cancel)]
    [InlineData((byte)FrameKind.Cancel | FrameLayout.LastFrame)]
    public void should_read_a_head_after_other_bytes(byte kind)
    {
        const int Offset = 3;
        byte[] frame = (kind & FrameLayout.LastFrame) == 0 ? [kind, 1, 5] : [kind, 5];
        byte[] bytes = [.. new byte[Offset], .. frame, 9];
        var content = new BinaryReader(bytes, Offset, Offset + frame.Length);

        var head = FrameReader.ReadHead(content)!.Value;

        Assert.Equal(frame.Length, head.Length);
        Assert.Equal(5u, head.Id);
        Assert.Equal(Offset, content.Offset);
    }
}

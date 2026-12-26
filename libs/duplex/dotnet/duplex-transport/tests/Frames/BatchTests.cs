using Typeport.Duplex.Internal.Frames;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Frames;

public class BatchTests
{
    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void should_write_slices_without_allocating_after_warmup(int slices)
    {
        var writer = new BinaryWriter();
        var key = SliceKey.CreateFromAlias(1);
        byte[] frame = [(byte)FrameKind.Cancel, 1, 5];

        void WriteBatch()
        {
            var batch = new BatchWriter(writer, BatchWriter.CoreMajor, slices);
            for (var index = 0; index < slices; index++)
                batch.WriteSlice(key, frame, 0, frame.Length, 0);
        }

        WriteBatch();
        var start = GC.GetAllocatedBytesForCurrentThread();
        for (var index = 0; index < 256; index++)
            WriteBatch();
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - start);
    }
}

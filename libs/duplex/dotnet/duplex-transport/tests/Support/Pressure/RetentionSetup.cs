using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Network;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests;

public abstract class RetentionSetup
{
    private protected const int MaxSharedBytes = 256 * 1024;

    private protected readonly InputRetention retention = new();
    private protected readonly Queue<Frame?> frames = new();
    private byte nextValue;

    private protected static byte[][] CreateRecords(Random random) =>
        Enumerable
            .Range(0, 6)
            .Select(index => new byte[index < 3 ? random.Next(1, 100) : random.Next(1, 200_000)])
            .ToArray();

    private protected void Enqueue(Random random, byte[] record)
    {
        if (random.Next(6) == 0)
        {
            retention.Enqueue(new DispatchEntry(() => { }));
            frames.Enqueue(null);
            return;
        }
        var start = random.Next(record.Length);
        Enqueue(record, start, start + random.Next(record.Length - start + 1));
    }

    private protected void Enqueue(byte[] record, int start, int end)
    {
        record.AsSpan(start, end - start).Fill(nextValue++);
        var frame = new Frame(FrameKind.Message) { Body = new BinaryReader(record, start, end) };
        retention.Enqueue(new DispatchEntry(() => { }, frame));
        frames.Enqueue(frame);
    }

    private protected void Dequeue()
    {
        Assert.Same(frames.Dequeue(), retention.Dequeue().Frame);
    }

    private long CountBytes() =>
        GetBodies().Select(body => body.Buffer).Distinct().Sum(b => (long)b.Length);

    private IEnumerable<BinaryReader> GetBodies() =>
        frames.Where(frame => frame != null).Select(frame => frame!.Body!);

    /// <summary>Returns whether the count has to be exact.</summary>
    private protected bool VerifyBytes()
    {
        var bytes = CountBytes();
        if (bytes >= MaxSharedBytes)
        {
            Assert.Equal(bytes, retention.Bytes);
            return true;
        }
        Assert.InRange(retention.Bytes, bytes, MaxSharedBytes - 1);
        return false;
    }

    private protected void VerifyCompaction()
    {
        var isAboveLimit = CountBytes() > MaxSharedBytes;
        // Compaction replaces the readers and preserves their records.
        var bodies = GetBodies().ToArray();
        retention.Compact();
        foreach (var (before, after) in bodies.Zip(GetBodies()))
        {
            Assert.True(ReadBody(before).SequenceEqual(ReadBody(after)));
            Assert.True(isAboveLimit || before == after);
        }
        if (!isAboveLimit)
            return;
        foreach (var record in GetBodies().GroupBy(body => body.Buffer))
            Assert.True(
                record.Key.Length == 0
                    || record.Sum(body => (long)body.UnreadLength) > record.Key.Length / 2
            );
    }

    private static ReadOnlySpan<byte> ReadBody(BinaryReader body) =>
        body.Buffer.AsSpan(body.Offset, body.UnreadLength);
}

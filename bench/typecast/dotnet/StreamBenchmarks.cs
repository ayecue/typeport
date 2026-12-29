using System.Buffers;
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Diagnosers;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Stream.Read;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Bench;

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class RecordStreamBenchmarks
{
    private const int SocketReadBytes = 64 * 1024;

    private byte[][] reads = [];
    private int expectedCount;
    private int expectedBytes;

    [Params("small-64k", "small-100b", "medium-64k", "large-4m")]
    public string Profile { get; set; } = "";

    [GlobalSetup]
    public void SetUp()
    {
        (expectedCount, expectedBytes, var readBytes) = Profile switch
        {
            "small-64k" => (1000, 32, SocketReadBytes),
            "small-100b" => (1000, 32, 100),
            "medium-64k" => (16, 64 * 1024, SocketReadBytes),
            _ => (1, 4 << 20, SocketReadBytes),
        };
        var payload = new byte[expectedBytes];
        for (var index = 0; index < payload.Length; index++)
        {
            payload[index] = (byte)(index & 0xff);
        }
        var headerWriter = new BinaryWriter();
        LengthEnvelope.Instance.WriteHeader(headerWriter, payload.Length);
        var header = headerWriter.ToArray();
        var recordLength = header.Length + payload.Length;
        var streamBytes = new byte[recordLength * expectedCount];
        for (var index = 0; index < expectedCount; index++)
        {
            var offset = index * recordLength;
            Buffer.BlockCopy(header, 0, streamBytes, offset, header.Length);
            Buffer.BlockCopy(payload, 0, streamBytes, offset + header.Length, payload.Length);
        }
        reads = Split(streamBytes, readBytes);
    }

    [Benchmark]
    public int Process()
    {
        var stream = new RecordStream(LengthEnvelope.Instance);
        var count = 0;
        for (var index = 0; index < reads.Length; index++)
        {
            var chunk = reads[index];
            stream.Process(
                chunk,
                chunk.Length,
                record =>
                {
                    if (record.Length != expectedBytes)
                    {
                        throw new InvalidOperationException("incomplete record");
                    }
                    count++;
                }
            );
        }
        if (count != expectedCount || stream.UnreadBytes != 0)
        {
            throw new InvalidOperationException("missing records");
        }
        return count;
    }

    private static byte[][] Split(byte[] data, int size)
    {
        var parts = new byte[(data.Length + size - 1) / size][];
        for (var index = 0; index < parts.Length; index++)
        {
            var start = index * size;
            var length = Math.Min(size, data.Length - start);
            parts[index] = new byte[length];
            Buffer.BlockCopy(data, start, parts[index], 0, length);
        }
        return parts;
    }
}

[MemoryDiagnoser]
[EventPipeProfiler(EventPipeProfile.CpuSampling)]
public class ChunkAssemblerBenchmarks
{
    private const int RecordBytes = 4 << 20;

    private readonly ChunkAssembler unpooled = new();
    private readonly ChunkAssembler pooled = new(ArrayPool<byte>.Shared);
    private byte[][] chunks = [];

    [Params(256, 64 * 1024)]
    public int ChunkBytes { get; set; }

    [GlobalSetup]
    public void SetUp()
    {
        var data = new byte[RecordBytes];
        for (var index = 0; index < data.Length; index++)
        {
            data[index] = (byte)(index & 0xff);
        }
        chunks = new byte[(data.Length + ChunkBytes - 1) / ChunkBytes][];
        for (var index = 0; index < chunks.Length; index++)
        {
            var start = index * ChunkBytes;
            var length = Math.Min(ChunkBytes, data.Length - start);
            chunks[index] = new byte[length];
            Buffer.BlockCopy(data, start, chunks[index], 0, length);
        }
    }

    [Benchmark]
    public int Unpooled()
    {
        var length = 0;
        for (var index = 0; index < chunks.Length; index++)
        {
            var outcome = unpooled.Add(
                chunks[index].AsSpan(),
                index == chunks.Length - 1,
                static () => RecordBytes
            );
            if (outcome.Kind == ChunkOutcomeKind.Complete)
            {
                length = outcome.Bytes!.Length;
            }
        }
        if (length != RecordBytes)
        {
            throw new InvalidOperationException("incomplete record");
        }
        return length;
    }

    [Benchmark]
    public int Pooled()
    {
        var length = 0;
        for (var index = 0; index < chunks.Length; index++)
        {
            var kind = pooled.AddRented(
                chunks[index].AsSpan(),
                index == chunks.Length - 1,
                static () => RecordBytes,
                out var record
            );
            if (kind == ChunkOutcomeKind.Complete)
            {
                length = record.Count;
                if (record.Count > 0)
                {
                    ArrayPool<byte>.Shared.Return(record.Array!);
                }
            }
        }
        if (length != RecordBytes)
        {
            throw new InvalidOperationException("incomplete record");
        }
        return length;
    }
}

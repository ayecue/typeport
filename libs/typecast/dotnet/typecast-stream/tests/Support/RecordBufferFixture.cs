using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Support;

public static class RecordBufferFixture
{
    public const int ReadBytes = 64 * 1024;
    public const int MaxRetainedBytes = 256 * 1024;
    public const int MaxRecordBytes = 1024 * 1024;

    public static List<byte[]> ReadAll(RecordStream stream, byte[] input) =>
        input
            .Chunk(ReadBytes)
            .SelectMany(chunk => RecordStreamFixture.ReadRecords(stream, chunk))
            .ToList();
}

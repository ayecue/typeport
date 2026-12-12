using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Support;

public static class RecordStreamFixture
{
    public static byte[] EncloseAll(params byte[][] records) =>
        records
            .SelectMany(record =>
                LengthEnvelope.Instance.CreateHeader(record.Length).Concat(record)
            )
            .ToArray();

    public static List<byte[]> ReadRecords(RecordStream stream, byte[] bytes)
    {
        var records = new List<byte[]>();

        stream.Process(bytes, bytes.Length, records.Add);

        return records;
    }
}

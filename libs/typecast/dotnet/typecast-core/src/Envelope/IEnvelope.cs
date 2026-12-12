#nullable enable

namespace Typeport.Typecast.Core.Envelope;

public interface IEnvelope
{
    int MaxHeaderBytes { get; }

    int MaxRecordBytes { get; }

    byte[] Footer { get; }

    byte[] CreateHeader(int length);

    /// <summary>Returns <c>null</c> while the record is incomplete.</summary>
    /// <exception cref="StreamException">A record longer than <paramref name="maxLength"/> or a malformed header.</exception>
    RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength);
}

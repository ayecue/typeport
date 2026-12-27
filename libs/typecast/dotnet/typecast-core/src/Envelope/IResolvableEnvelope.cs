#nullable enable

namespace Typeport.Typecast.Core.Envelope;

public interface IResolvableEnvelope : IEnvelope
{
    /// <summary>
    /// Returns the total framed byte length (header, payload, and footer) once the record's header
    /// is complete, or <c>null</c> while the header itself is still incomplete.
    /// </summary>
    /// <exception cref="StreamException">A record longer than <paramref name="maxLength"/> or a malformed header.</exception>
    int? ResolveRecordSize(byte[] bytes, int start, int end, int maxLength);
}

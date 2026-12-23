#nullable enable

namespace Typeport.Typecast.Core.Envelope;

public interface IResumableEnvelope : IEnvelope
{
    /// <summary>
    /// Like <see cref="IEnvelope.FindRecord"/>, with <paramref name="previousLength"/> bytes
    /// at <paramref name="start"/> already reported incomplete. The buffer may have moved.
    /// The limit still covers the full record.
    /// </summary>
    RecordSpan? ResumeRecord(byte[] bytes, int start, int end, int maxLength, int previousLength);
}

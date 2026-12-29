using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Stream.Tests.Support;

internal sealed class TracingEnvelope(IResumableEnvelope inner) : IResumableEnvelope
{
    public List<int> PrefixLengths { get; } = [];
    public int MaxHeaderBytes => inner.MaxHeaderBytes;
    public int MaxRecordBytes => inner.MaxRecordBytes;
    public byte[] Footer => inner.Footer;

    public byte[] CreateHeader(int length) => inner.CreateHeader(length);

    public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength) =>
        inner.FindRecord(bytes, start, end, maxLength);

    public RecordSpan? ResumeRecord(
        byte[] bytes,
        int start,
        int end,
        int maxLength,
        int previousLength
    )
    {
        PrefixLengths.Add(previousLength);
        return inner.ResumeRecord(bytes, start, end, maxLength, previousLength);
    }
}

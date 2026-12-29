using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Stream.Tests.Support;

internal sealed class BufferTracingEnvelope(IEnvelope inner) : IEnvelope
{
    public List<int> BufferSizes { get; } = [];
    public int MaxHeaderBytes => inner.MaxHeaderBytes;
    public int MaxRecordBytes => inner.MaxRecordBytes;
    public byte[] Footer => inner.Footer;

    public byte[] CreateHeader(int length) => inner.CreateHeader(length);

    public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength)
    {
        BufferSizes.Add(bytes.Length);
        return inner.FindRecord(bytes, start, end, maxLength);
    }
}

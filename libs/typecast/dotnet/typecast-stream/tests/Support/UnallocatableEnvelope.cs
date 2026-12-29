using Typeport.Typecast.Core.Envelope;

namespace Typeport.Typecast.Stream.Tests.Support;

/// <summary>Finds a record longer than the runtime's longest array.</summary>
internal sealed class UnallocatableEnvelope : IEnvelope
{
    public int MaxHeaderBytes => 0;
    public int MaxRecordBytes => int.MaxValue;
    public byte[] Footer => [];

    public byte[] CreateHeader(int length) => [];

    public RecordSpan? FindRecord(byte[] bytes, int start, int end, int maxLength) =>
        new(0, int.MaxValue, int.MaxValue);
}

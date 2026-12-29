using Typeport.Typecast.Stream.Read;

namespace Typeport.Typecast.Stream.Tests.Support;

internal sealed class RecordingQuota(int maxLength = int.MaxValue) : IRecordQuota
{
    public List<int> Reserved { get; } = [];

    public List<int> Released { get; } = [];

    public bool TryReserve(int length)
    {
        if (length > maxLength)
            return false;
        Reserved.Add(length);
        return true;
    }

    public void Release(int length) => Released.Add(length);
}

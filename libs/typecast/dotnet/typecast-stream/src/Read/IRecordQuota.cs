#nullable enable

namespace Typeport.Typecast.Stream.Read;

/// <summary>Limits the records that a <see cref="RecordStream"/> passes on.</summary>
public interface IRecordQuota
{
    /// <summary>Precedes the allocation of the record. Returns false to stop reading.</summary>
    bool TryReserve(int length);

    void Release(int length);
}

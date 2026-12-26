using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Support.Input;

internal static class HandoffSetup
{
    internal const int ReadBytes = 64 * 1024;
    internal const int MaxRecords = 8;
    internal const int MaxBytes = 256 * 1024;

    /// <summary>Longer than the reader needs to exceed a limit that isn't enforced.</summary>
    internal static readonly TimeSpan SettleTime = TimeSpan.FromMilliseconds(200);

    internal static byte[] EncloseRecords(int count, int length)
    {
        var input = new MemoryStream();
        for (var index = 0; index < count; index++)
        {
            var record = new byte[length];
            record[0] = (byte)index;
            input.Write(Enclose(record));
        }
        return input.ToArray();
    }
}

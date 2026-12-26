#nullable enable
namespace Typeport.Duplex.Internal.Scheduler;

internal interface IScheduledTransport
{
    bool HasFlushRequest { get; set; }

    int HandleWork(int limit);

    bool HasWork();

    void Flush();

    bool IsIdle();
}

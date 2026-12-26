namespace Typeport.Duplex.Example.Export.Tests.Support;

public abstract class WorkerSetup
{
    private protected readonly MonitoredHub target = new();
    private protected readonly RecordingSink sink = new();
}

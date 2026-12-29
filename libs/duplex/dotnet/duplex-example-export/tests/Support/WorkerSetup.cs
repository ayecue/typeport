namespace Typeport.Duplex.Example.Export.Tests.Support;

internal class WorkerSetup
{
    internal readonly MonitoredHub target = new();
    internal readonly RecordingSink sink = new();
}

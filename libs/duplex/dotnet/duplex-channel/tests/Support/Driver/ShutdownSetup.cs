namespace Typeport.Duplex.Tests.Driver;

public abstract class ShutdownSetup
{
    private protected readonly BoundedDriver driver = new();

    private protected sealed class BoundedDriver : StartupDriver, IRecordCapacity, IFailureReports
    {
        public RecordCapacity RecordCapacity { get; set; } = new(100, 100);
    }
}

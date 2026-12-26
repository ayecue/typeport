using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class RefusalSetup
{
    private protected readonly Hub hub = new();
    private protected readonly MemoryDriver driver = new();

    public enum SecurityKind
    {
        None,
        Passive,
        Initiator,
    }

    private protected static RecordSecurity? CreateSecurity(SecurityKind kind) =>
        kind == SecurityKind.None ? null : new RecordSecurity(kind == SecurityKind.Initiator);

    /// <summary>The inner exception lets a driver distinguish a refusal from a failure of the security.</summary>
    private protected void AssertRefusal(Exception? error)
    {
        var refusal = Assert.IsType<InvalidOperationException>(error);
        var cause = Assert.IsType<OperationCanceledException>(refusal.InnerException);
        Assert.Equal(hub.StopToken, cause.CancellationToken);
    }
}

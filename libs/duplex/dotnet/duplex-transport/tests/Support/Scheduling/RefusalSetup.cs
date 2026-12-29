using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public enum SecurityKind
{
    None,
    Passive,
    Initiator,
}

internal sealed class RefusalSetup
{
    internal readonly Hub hub = new();
    internal readonly MemoryDriver driver = new();

    internal static RecordSecurity? CreateSecurity(SecurityKind kind) =>
        kind == SecurityKind.None ? null : new RecordSecurity(kind == SecurityKind.Initiator);

    /// <summary>The inner exception lets a driver distinguish a refusal from a failure of the security.</summary>
    internal void AssertRefusal(Exception? error)
    {
        var refusal = Assert.IsType<InvalidOperationException>(error);
        var cause = Assert.IsType<OperationCanceledException>(refusal.InnerException);
        Assert.Equal(hub.StopToken, cause.CancellationToken);
    }
}

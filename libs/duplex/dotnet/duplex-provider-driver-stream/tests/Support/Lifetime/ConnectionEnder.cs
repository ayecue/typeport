using System.Collections.Concurrent;
using Typeport.Duplex.IO.Stream;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Provider.Driver.Stream.Tests.Support.TcpSetup;

namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime;

/// <summary>Ends each connection while it is being accepted, and retains none of its resources.</summary>
internal sealed class ConnectionEnder(EndKind kind)
{
    private readonly ConcurrentQueue<WeakReference> resources = [];
    private int shutdownCount;

    /// <summary>The reasons reported to the channels.</summary>
    public ConcurrentQueue<ErrorCode> CloseReasons { get; } = [];

    public int ShutdownCount => Volatile.Read(ref shutdownCount);

    public void Accept(Transport transport, StreamDriver driver)
    {
        resources.Enqueue(new WeakReference(transport));
        resources.Enqueue(new WeakReference(driver));
        var channel = new CalculatorChannel(transport, new FixtureSetup.Logger([]));
        channel.OnClose += CloseReasons.Enqueue;
        transport.OnShutdown += () => Interlocked.Increment(ref shutdownCount);
        switch (kind)
        {
            case EndKind.Disconnect:
                transport.Disconnect();
                break;
            case EndKind.Abort:
                driver.Abort();
                break;
            case EndKind.Dispose:
                driver.Dispose();
                break;
        }
    }

    /// <summary>Waits for the reader threads to exit, which retain their driver until then.</summary>
    public bool WaitForRelease() =>
        SpinWait.SpinUntil(
            () =>
            {
                GC.Collect();
                GC.WaitForPendingFinalizers();
                return resources.All(resource => !resource.IsAlive);
            },
            WaitLimit
        );
}

using Typeport.Duplex.Internal.IO.WebSocket;

namespace Typeport.Duplex.IO.WebSocket.Tests.Support;

internal sealed class DriverSetup
{
    public static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);

    /// <summary>Longer than a reader needs to start the reads its limits permit.</summary>
    private static readonly TimeSpan SettleTime = TimeSpan.FromMilliseconds(100);

    public DriverSetup(WebSocketLimits? limits = null)
    {
        Receiver = new RecordingReceiver(Hub);
        Closer = new SocketCloser(Socket);
        Driver = new WebSocketDriver(
            Socket,
            limits ?? new WebSocketLimits(),
            DriverRoles.Client,
            Closer
        );
    }

    public Hub Hub { get; } = new();

    public FakeSocket Socket { get; } = new();

    public RecordingReceiver Receiver { get; }

    public SocketCloser Closer { get; }

    public WebSocketDriver Driver { get; }

    public static DriverSetup Start(WebSocketLimits? limits = null)
    {
        var setup = new DriverSetup(limits);
        setup.Driver.Start(setup.Receiver);
        return setup;
    }

    public void RunUntil(Func<bool> isDone) => RunUntil(Hub, isDone);

    public static void RunUntil(Hub hub, Func<bool> isDone)
    {
        var limit = DateTime.UtcNow + WaitLimit;
        while (true)
        {
            hub.RunReadyWork();
            if (isDone())
                return;
            if (DateTime.UtcNow > limit)
                throw new TimeoutException("the hub made no progress");
            Thread.Sleep(1);
        }
    }

    public void Settle()
    {
        Thread.Sleep(SettleTime);
        Hub.RunReadyWork();
    }
}

namespace Typeport.Duplex.Tests.Support;

internal sealed class HeartbeatStream(CancellationTokenSource cancel) : MemoryStream
{
    public int Flushes { get; private set; }

    public override Task FlushAsync(CancellationToken token)
    {
        if (++Flushes == 2)
            cancel.Cancel();
        return Task.CompletedTask;
    }
}

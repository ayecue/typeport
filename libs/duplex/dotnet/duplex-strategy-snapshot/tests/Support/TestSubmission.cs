namespace Typeport.Duplex.Strategy.Tests;

internal sealed class RejectedException : Exception;

internal sealed class UnavailableException : Exception;

internal sealed class TestSubmission(object binding, uint key, int bytes, long now)
    : IDeliverySubmission
{
    public object Binding => binding;
    public uint Key => key;
    public int Bytes => bytes;
    public long Now => now;
    public Exception? Failure { get; init; }
    public object? Handle { get; private set; }
    public object? Previous { get; private set; }

    private Action<object>? commit;

    public void Store(Action<object> commit, object? previous = null)
    {
        if (Failure != null)
            throw Failure;
        Assert.Null(this.commit);
        this.commit = commit;
        Previous = previous;
    }

    public void Commit() => commit!(Handle = new object());

    public Exception Reject() => new RejectedException();

    public Exception CreateUnavailable() => new UnavailableException();
}

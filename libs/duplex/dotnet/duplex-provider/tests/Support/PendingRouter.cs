namespace Typeport.Duplex.Tests;

/// <summary>Defers its decision until <see cref="Complete"/> and registers the callbacks for its cancellation.</summary>
internal sealed class PendingRouter(params Action[] callbacks) : ProviderRouter
{
    private readonly TaskCompletionSource<HandshakeValidationOutcome> decision = new();

    public object? Open { get; private set; }

    public CancellationToken Cancellation { get; private set; }

    public int OpenCount { get; private set; }

    public override void Notify(Message message) { }

    public override ValueTask<HandshakeValidationOutcome> ValidateAsync(
        object? open,
        CancellationToken cancellation
    )
    {
        OpenCount++;
        Open = open;
        Cancellation = cancellation;
        foreach (var callback in callbacks)
            cancellation.Register(callback);
        return new(decision.Task);
    }

    public void Complete(HandshakeValidationOutcome result) => decision.SetResult(result);
}

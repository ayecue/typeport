using System.Threading.Tasks.Sources;
using Typeport.Duplex.TestSupport.Login.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class DecisionSource(HandshakeDecision<Session, Denial> acceptance)
    : IValueTaskSource<HandshakeDecision<Session, Denial>>
{
    private ManualResetValueTaskSourceCore<HandshakeDecision<Session, Denial>> source;
    public int Consumptions { get; private set; }

    public ValueTask<HandshakeDecision<Session, Denial>> GetDecision() => new(this, source.Version);

    public void Complete() => source.SetResult(acceptance);

    public HandshakeDecision<Session, Denial> GetResult(short token)
    {
        Consumptions++;
        return source.GetResult(token);
    }

    public ValueTaskSourceStatus GetStatus(short token) => source.GetStatus(token);

    public void OnCompleted(
        Action<object?> continuation,
        object? state,
        short token,
        ValueTaskSourceOnCompletedFlags flags
    ) => source.OnCompleted(continuation, state, token, flags);
}

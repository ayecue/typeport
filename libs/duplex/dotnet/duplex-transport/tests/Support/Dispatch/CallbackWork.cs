using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests;

internal sealed class CallbackWork(Action dispatch, Func<bool>? requiresCapacity = null)
    : ICapacityWork
{
    public bool RequiresCapacity => requiresCapacity?.Invoke() == true;

    public void Dispatch() => dispatch();

    public void Reject(ErrorCode reason) => Assert.Fail($"Unexpected rejection: {reason}");
}

#nullable enable
using System;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ChannelEventSource
{
    public event Action<ErrorCode>? OnEnd;

    public event Action<ErrorCode>? OnClose;

    public event Action<Health>? OnHealth;

    public void RaiseEnd(ErrorCode reason) => OnEnd?.Invoke(reason);

    public void RaiseClose(ErrorCode reason) => OnClose?.Invoke(reason);

    public void RaiseHealth(Health health) => OnHealth?.Invoke(health);
}

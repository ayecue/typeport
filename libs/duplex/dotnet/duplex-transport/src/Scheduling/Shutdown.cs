#nullable enable
using System;

namespace Typeport.Duplex.Internal.Network;

/// <summary>Reports a completed shutdown once per group of attached channels.</summary>
internal sealed class ShutdownSignal
{
    private readonly Hub hub;
    private readonly Func<bool> isFinished;
    private bool isScheduled;
    private bool isRaised;
    private bool hasAttached;

    public ShutdownSignal(Hub hub, Func<bool> isFinished)
    {
        this.hub = hub;
        this.isFinished = isFinished;
    }

    public event Action? OnShutdown;

    public void HandleAttach()
    {
        hasAttached = true;
        isRaised = false;
    }

    /// <summary>Checks after the last close callback had a chance to attach another channel.</summary>
    public void Schedule()
    {
        if (!hasAttached || OnShutdown == null || isScheduled || isRaised)
            return;
        isScheduled = true;
        if (!hub.Post(Check))
            Check();
    }

    private void Check()
    {
        isScheduled = false;
        if (isFinished())
            Raise();
    }

    public void Raise()
    {
        if (isRaised)
            return;
        isRaised = true;
        OnShutdown?.Invoke();
    }
}

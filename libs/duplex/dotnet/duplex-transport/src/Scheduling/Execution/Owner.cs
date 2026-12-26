#nullable enable
using System;
using System.Threading;

namespace Typeport.Duplex.Internal.Scheduler;

/// <summary>The constructing thread owns a manual hub. <see cref="Transfer"/> selects a dedicated thread instead.</summary>
internal sealed class HubOwner
{
    private readonly object gate = new();
    private volatile Thread? thread = Thread.CurrentThread;
    private volatile bool isDedicated;
    private bool isAttached;
    private int attachmentsInProgress;
    private bool isPumping;

    public bool IsDedicated => isDedicated;

    public bool IsCurrent() => Thread.CurrentThread == thread;

    public void Verify()
    {
        if (!IsCurrent())
            throw new InvalidOperationException(
                "the hub belongs to another thread; submit the work with Hub.Post"
            );
    }

    /// <summary>Withdraws ownership from the current thread until <see cref="Resume"/>. Requires the owner.</summary>
    public Thread? Suspend()
    {
        Verify();
        var current = thread;
        thread = null;
        return current;
    }

    public void Resume(Thread? current) => thread = current;

    /// <summary>A security callback can try to start the hub or construct another transport.</summary>
    public void BeginAttach()
    {
        lock (gate)
        {
            Verify();
            attachmentsInProgress++;
        }
    }

    public void EndAttach(bool success)
    {
        lock (gate)
        {
            attachmentsInProgress--;
            isAttached |= success;
        }
    }

    public void Transfer(Thread runner)
    {
        lock (gate)
        {
            if (isDedicated)
                throw new InvalidOperationException("the hub has already started");
            if (isAttached || attachmentsInProgress != 0 || isPumping)
                throw new InvalidOperationException(
                    "start the hub before running its work or creating a transport"
                );
            thread = runner;
            isDedicated = true;
        }
    }

    public void BeginPump()
    {
        if (!TryBeginPump())
            throw new InvalidOperationException("the hub is already running its work");
    }

    public bool TryBeginPump()
    {
        lock (gate)
        {
            Verify();
            if (isPumping)
                return false;
            isPumping = true;
            return true;
        }
    }

    public void EndPump()
    {
        lock (gate)
        {
            isPumping = false;
        }
    }
}

#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.Internal.Scheduler;

internal sealed class DispatchCycle
{
    private const int MaxMessagesPerCycle = 1024;
    private const int MaxMessagesPerTurn = 16;

    private readonly Hub hub;
    private readonly Queue<IScheduledTransport> otherTransports = new();
    private IScheduledTransport? nextTransport;
    private int receiveDepth;
    private bool isCycleActive;
    private bool isCycleScheduled;
    private bool isStopped;

    public DispatchCycle(Hub hub) => this.hub = hub;

    internal void BeginReceive() => receiveDepth++;

    /// <summary>Runs a cycle immediately unless the previous one yielded to the tasks posted before it.</summary>
    internal void EndReceive()
    {
        receiveDepth--;
        if (receiveDepth == 0 && !isCycleActive && !isCycleScheduled)
        {
            RunCycle();
        }
    }

    internal void AddTransportWithWork(IScheduledTransport transport)
    {
        if (isStopped)
            return;
        Enqueue(transport);
        if (receiveDepth == 0 && !isCycleActive)
        {
            ScheduleCycle();
        }
    }

    internal void Stop()
    {
        isStopped = true;
        nextTransport = null;
        otherTransports.Clear();
    }

    // A receive on one transport can run without touching the queue.
    private void Enqueue(IScheduledTransport transport)
    {
        if (nextTransport == null)
            nextTransport = transport;
        else
            otherTransports.Enqueue(transport);
    }

    private void ScheduleCycle()
    {
        if (isCycleScheduled)
        {
            return;
        }
        isCycleScheduled = true;
        hub.Post(() =>
        {
            isCycleScheduled = false;
            hub.Budget.Delegate();
            try
            {
                RunCycle();
            }
            finally
            {
                hub.Budget.EndDelegation();
            }
        });
    }

    private void RunCycle()
    {
        if (isCycleActive || nextTransport == null)
        {
            return;
        }
        if (hub.Budget.IsExhausted())
        {
            ScheduleCycle();
            return;
        }
        isCycleActive = true;
        try
        {
            hub.Budget.BeginCycle();
            var handledCount = 0;
            while (
                nextTransport != null
                && handledCount < MaxMessagesPerCycle
                && !hub.Budget.IsExhausted()
            )
            {
                var transport = nextTransport;
                nextTransport = otherTransports.Count == 0 ? null : otherTransports.Dequeue();
                try
                {
                    handledCount += transport.HandleWork(
                        Math.Min(MaxMessagesPerTurn, MaxMessagesPerCycle - handledCount)
                    );
                }
                finally
                {
                    if (!isStopped && transport.HasWork())
                    {
                        Enqueue(transport);
                    }
                }
            }
        }
        finally
        {
            hub.Budget.EndCycle();
            isCycleActive = false;
            if (nextTransport != null)
            {
                ScheduleCycle();
            }
        }
    }
}

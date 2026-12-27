#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Internal.Network;

internal sealed class DeliveryRegistry
{
    private enum AdvanceDisposition
    {
        Normal,
        WriteDuringAdvance,
        AdvanceDue,
        SkipRepeat,
    }

    private static readonly ConditionalWeakTable<IDeliveryStrategy, object> registrations = new();
    private readonly List<IDeliveryStrategy> strategies = new();
    private readonly Dictionary<Type, (long LastAdvanceTime, AdvanceDisposition Status)> advances =
        new();
    private readonly HashSet<Type> strategySet = new();
    private readonly Dictionary<(SliceRoute, MessageType), StrategyBinding> bindings = new();
    private readonly DeliverySelection selection;

    public DeliveryRegistry() => selection = new DeliverySelection(Storage);

    internal DeliveryStorage Storage { get; } = new();

    public bool IsBound(StrategyBinding binding, MessageType type) =>
        bindings.TryGetValue((binding.Route, type), out var current) && current == binding;

    public bool IsReady => strategies.Exists(s => s.IsReady);

    public bool IsAdvancing => strategySet.Count != 0;

    public long GetDeadline()
    {
        var deadline = long.MaxValue;
        foreach (var strategy in strategies)
        {
            var due = strategy.Deadline;
            if (
                !advances.TryGetValue(strategy.GetType(), out var last)
                || last.Status == AdvanceDisposition.AdvanceDue
                || due > last.LastAdvanceTime
            )
                deadline = Math.Min(deadline, due);
        }
        return deadline;
    }

    public void Register(IDeliveryStrategy strategy)
    {
        if (strategies.Exists(s => s.GetType() == strategy.GetType()))
            throw ChannelException.CreateUnavailable();
        registrations.Add(strategy, new object());
        strategies.Add(strategy);
    }

    public void Bind<TStrategy, TOptions>(
        SliceRoute route,
        MessageType type,
        TOptions options,
        Func<bool> isCurrent
    )
        where TStrategy : class, IDeliveryStrategy<TOptions>
    {
        if (
            bindings.ContainsKey((route, type))
            || strategies.Find(s => s.GetType() == typeof(TStrategy)) is not TStrategy strategy
        )
            throw ChannelException.CreateUnavailable();
        var id = new object();
        var limit = strategy.Bind(id, options);
        if (
            limit <= 0
            || limit > DeliveryLimits.MaxBufferedBytes
            || !isCurrent()
            || bindings.ContainsKey((route, type))
        )
        {
            strategy.Release(id);
            throw ChannelException.CreateUnavailable();
        }
        bindings.Add((route, type), new StrategyBinding(strategy, route, id, limit));
    }

    public StrategyBinding GetBinding(SliceRoute route, MessageType type) =>
        bindings.TryGetValue((route, type), out var binding)
            ? binding
            : throw ChannelException.CreateUnavailable();

    public DeliveryStatus Submit(
        StrategyBinding binding,
        MessageType type,
        uint key,
        byte[] bytes,
        long now,
        Func<long> getOccupancy
    )
    {
        var strategy = binding.Strategy;
        if (!IsAdvancing)
            Advance(now);
        else if (!strategySet.Contains(strategy.GetType()))
            AdvanceStrategy(strategy, now);
        if (!IsBound(binding, type))
            throw ChannelException.CreateUnavailable();
        var candidate = new SubmissionCandidate(
            this,
            new PendingDelivery(binding, key, bytes),
            type,
            now,
            getOccupancy
        );
        var previousDeadline = strategy.Deadline;
        DeliveryStatus? status = null;
        try
        {
            var result = candidate.Submit();
            status = result;
            return result;
        }
        finally
        {
            if (status != null || strategy.Deadline != previousDeadline)
                RefreshDeadline(strategy, previousDeadline, status);
        }
    }

    /// <summary>Advances due strategies. The caller schedules the next deadline afterwards.</summary>
    public void Advance(long now)
    {
        if (IsAdvancing)
            return;
        foreach (var strategy in strategies)
            AdvanceStrategy(strategy, now);
    }

    // An advance can schedule its own flush. Repeating the advance on that flush alone could loop at the same deadline.
    public void HandleWriteDuringAdvance()
    {
        foreach (var type in strategySet)
        {
            var last = advances[type];
            if (last.Status == AdvanceDisposition.Normal)
                advances[type] = (last.LastAdvanceTime, AdvanceDisposition.WriteDuringAdvance);
        }
    }

    private void AdvanceStrategy(IDeliveryStrategy strategy, long now)
    {
        var type = strategy.GetType();
        var deadline = strategy.Deadline;
        if (deadline > now)
        {
            advances.Remove(type);
            return;
        }
        // A stale deadline cannot schedule itself, but a later flush can still expire frames.
        if (
            advances.TryGetValue(type, out var last)
            && last.Status != AdvanceDisposition.AdvanceDue
            && (
                now <= last.LastAdvanceTime
                || (deadline <= last.LastAdvanceTime && last.Status != AdvanceDisposition.Normal)
            )
        )
            return;
        advances[type] = (now, AdvanceDisposition.Normal);
        strategySet.Add(type);
        var active = true;
        try
        {
            strategy.Advance(
                now,
                id =>
                {
                    if (
                        active
                        && Storage.TryGet(id, out var frame)
                        && frame.Binding.Strategy == strategy
                    )
                        Storage.Remove(id);
                }
            );
            // A callback can clear and recreate the same deadline on every call.
            if (
                last.Status == AdvanceDisposition.AdvanceDue
                && advances[type].Status == AdvanceDisposition.AdvanceDue
            )
                advances[type] = (now, AdvanceDisposition.SkipRepeat);
        }
        catch
        {
            advances[type] = (now, AdvanceDisposition.SkipRepeat);
            throw;
        }
        finally
        {
            active = false;
            strategySet.Remove(type);
        }
    }

    private void RefreshDeadline(
        IDeliveryStrategy strategy,
        long? previousDeadline = null,
        DeliveryStatus? status = null
    )
    {
        if (IsAdvancing)
        {
            if (previousDeadline == null)
                return;
            // A submission to a sibling can schedule a flush of its own.
            HandleWriteDuringAdvance();
        }
        var type = strategy.GetType();
        if (strategySet.Contains(type))
        {
            var last = advances[type];
            // The callback may have tested readiness before the first handle was stored.
            if (
                strategy.Deadline != previousDeadline
                || (status == DeliveryStatus.Stored && !strategy.IsReady)
            )
                advances[type] = (last.LastAdvanceTime, AdvanceDisposition.AdvanceDue);
            else if (last.Status != AdvanceDisposition.AdvanceDue)
                advances[type] = (last.LastAdvanceTime, AdvanceDisposition.SkipRepeat);
            return;
        }
        advances.Remove(type);
    }

    public bool Invalidate(SliceRoute route, MessageType type, uint key)
    {
        if (!bindings.TryGetValue((route, type), out var binding))
            return false;
        var id = binding.Strategy.Invalidate(binding.Id, key);
        if (
            id == null
            || !Storage.TryGet(id, out var frame)
            || frame.Binding != binding
            || frame.Key != key
        )
            return false;
        RefreshDeadline(binding.Strategy);
        Storage.Remove(id);
        return true;
    }

    public void Flush(SliceRoute route)
    {
        foreach (var pair in GetBindings(route))
            if (IsBound(pair.Value, pair.Key))
            {
                var strategy = pair.Value.Strategy;
                try
                {
                    strategy.Flush(pair.Value.Id);
                }
                finally
                {
                    RefreshDeadline(strategy);
                }
            }
    }

    private List<KeyValuePair<MessageType, StrategyBinding>> GetBindings(SliceRoute route)
    {
        var matches = new List<KeyValuePair<MessageType, StrategyBinding>>();
        foreach (var pair in bindings)
            if (pair.Value.Route.Equals(route))
                matches.Add(
                    new KeyValuePair<MessageType, StrategyBinding>(pair.Key.Item2, pair.Value)
                );
        return matches;
    }

    public void Release(SliceRoute route)
    {
        var matches = GetBindings(route);
        foreach (var pair in matches)
        {
            pair.Value.IsReleased = true;
            bindings.Remove((route, pair.Key));
        }
        Storage.Release(route);
        foreach (var pair in matches)
        {
            var strategy = pair.Value.Strategy;
            try
            {
                strategy.Release(pair.Value.Id);
            }
            finally
            {
                RefreshDeadline(strategy);
            }
        }
    }

    public void Clear()
    {
        var snapshot = new List<StrategyBinding>(bindings.Values);
        foreach (var binding in snapshot)
            binding.IsReleased = true;
        bindings.Clear();
        Storage.Clear();
        foreach (var binding in snapshot)
            binding.Strategy.Release(binding.Id);
    }

    public void Select(
        int budget,
        Func<SliceRoute, Outbox?> getOutput,
        Action<SliceRoute, byte[]> append
    )
    {
        if (IsAdvancing)
            return;
        var strategy = selection.Select(
            strategies,
            budget,
            getOutput,
            append,
            out var previousDeadline
        );
        if (strategy == null || !advances.TryGetValue(strategy.GetType(), out var last))
            return;
        if (last.Status is not (AdvanceDisposition.Normal or AdvanceDisposition.WriteDuringAdvance))
            return;
        var due = strategy.Deadline;
        if (due > last.LastAdvanceTime)
            return;
        // Only this strategy's remaining handles can require a second advance at the same deadline.
        if (due != previousDeadline || Storage.HasPending(strategy))
            advances.Remove(strategy.GetType());
        else
            advances[strategy.GetType()] = (last.LastAdvanceTime, AdvanceDisposition.SkipRepeat);
    }
}

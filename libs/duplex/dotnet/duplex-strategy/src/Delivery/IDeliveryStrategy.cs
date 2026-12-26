#nullable enable
using System;

namespace Typeport.Duplex.Strategy;

public interface IDeliveryStrategy
{
    bool IsReady { get; }
    long Deadline { get; }

    /// <summary>Core advances due strategies through the offer time and releases discarded bytes first. An expired key starts a new slot.</summary>
    void Offer(IOffer offer);
    void Advance(long now, Action<object> discard);
    void Flush(object binding);
    object? Invalidate(object binding, uint key);
    void Select(Func<object, Selection> include);
    void Release(object binding);
}

public interface IDeliveryStrategy<in TOptions> : IDeliveryStrategy
{
    int Bind(object binding, TOptions options);
}

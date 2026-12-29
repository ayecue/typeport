using System;

namespace Typeport.Duplex;

public readonly struct StreamItem<T>
{
    private readonly T value;

    public StreamItem(T value)
    {
        this.value = value;
        HasValue = true;
    }

    public bool HasValue { get; }

    public T Value => HasValue ? value : throw new InvalidOperationException();
}

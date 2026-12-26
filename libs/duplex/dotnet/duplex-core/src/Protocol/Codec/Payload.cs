#nullable enable
using System;

namespace Typeport.Duplex;

public abstract class PayloadType
{
    private protected PayloadType(string name, Type type)
    {
        Name = name;
        Type = type;
    }

    public string Name { get; }

    public Type Type { get; }
}

public sealed class PayloadType<T> : PayloadType
{
    public PayloadType(string name)
        : base(name, typeof(T)) { }
}

#nullable enable
using System;

namespace Typeport.Typecast.Termbase;

public sealed class FieldException : Exception
{
    public FieldException(uint? variant, string message)
        : base(message)
    {
        Variant = variant;
    }

    public uint? Variant { get; }

    public FieldException WithVariant(uint index) => new FieldException(index, Message);
}

#nullable enable
using System;

namespace Typeport.Typecast.Binary.Errors;

public sealed class DecodeException : Exception
{
    public DecodeException(string message)
        : base(message) { }
}

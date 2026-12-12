#nullable enable
using System;

namespace Typeport.Typecast.Core.Envelope;

public sealed class StreamException : Exception
{
    private StreamException(string message)
        : base(message) { }

    public static StreamException CreateRecordSize(long length, int maximum) =>
        new($"a record of {length} bytes is longer than {maximum}");

    public static StreamException CreateHeaderSize(int maximum) =>
        new($"a record header exceeds {maximum} bytes");

    public static StreamException CreateIncomplete() => new("the input ends inside a record");
}

#nullable enable
using System;

namespace Typeport.Duplex.Diagnostics.Events;

public sealed class LogOptions
{
    public const int DefaultCapacity = 64;

    public const int MaxCapacity = 1024;

    /// <param name="minimum">Less severe events take no space.</param>
    /// <param name="capacity">The number of unread events each transport stores.</param>
    public LogOptions(LogSeverity minimum = LogSeverity.Warning, int capacity = DefaultCapacity)
    {
        if (!Enum.IsDefined(typeof(LogSeverity), minimum))
            throw new ArgumentOutOfRangeException(nameof(minimum));
        if (capacity < 1 || capacity > MaxCapacity)
            throw new ArgumentOutOfRangeException(nameof(capacity));
        Minimum = minimum;
        Capacity = capacity;
    }

    public LogSeverity Minimum { get; }

    public int Capacity { get; }
}

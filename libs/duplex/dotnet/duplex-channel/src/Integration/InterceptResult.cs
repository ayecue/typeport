#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex;

public enum InterceptOutcomeKind
{
    Pass,
    Handled,
    RespondEnd,
    RespondFailure,
    RespondStream,
    Reject,
}

public sealed class InterceptResult
{
    private InterceptResult(
        InterceptOutcomeKind kind,
        object? value = null,
        object? start = null,
        IReadOnlyList<object?>? items = null,
        ErrorCode errorCode = default
    )
    {
        Kind = kind;
        Value = value;
        Start = start;
        Items = items ?? Array.Empty<object?>();
        ErrorCode = errorCode;
    }

    public InterceptOutcomeKind Kind { get; }
    public object? Value { get; }
    public object? Start { get; }
    public IReadOnlyList<object?> Items { get; }
    public ErrorCode ErrorCode { get; }

    public static InterceptResult Pass { get; } = new(InterceptOutcomeKind.Pass);
    public static InterceptResult Handled { get; } = new(InterceptOutcomeKind.Handled);

    public static InterceptResult RespondEnd(object? value) =>
        new(InterceptOutcomeKind.RespondEnd, value: value);

    public static InterceptResult RespondFailure(object? value) =>
        new(InterceptOutcomeKind.RespondFailure, value: value);

    public static InterceptResult RespondStream(
        object? start,
        IReadOnlyList<object?> items,
        object? end = null
    ) => new(InterceptOutcomeKind.RespondStream, value: end, start: start, items: items);

    public static InterceptResult Reject(ErrorCode code) =>
        new(InterceptOutcomeKind.Reject, errorCode: code);
}

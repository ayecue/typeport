#nullable enable
using System;

namespace Typeport.Duplex;

public sealed class ExchangeOperations
{
    private readonly Func<IExchangeFactory, object> create;
    private readonly Func<object?, bool, object?>? createResult;

    private ExchangeOperations(
        ExchangeType type,
        Func<IExchangeFactory, object> create,
        Func<object?, bool, object?>? createResult
    )
    {
        Type = type;
        this.create = create;
        this.createResult = createResult;
    }

    public ExchangeType Type { get; }

    public static ExchangeOperations Create<I, E, S, O, R>(ExchangeType type)
    {
        Validate<I, E, S, O, R>(type);
        if (type.Failure != null)
            throw new ArgumentException(
                "A declared failure requires a result factory.",
                nameof(type)
            );
        return new ExchangeOperations(type, factory => factory.Create<I, E, S, O, R>(), null);
    }

    public static ExchangeOperations Create<I, E, S, O, R, F>(ExchangeType type)
    {
        Validate<I, E, S, O, R>(type);
        if (type.Failure is not PayloadType<F>)
            throw new ArgumentException("Mismatched failure type.", nameof(type));
        return new ExchangeOperations(
            type,
            factory => factory.Create<I, E, S, O, CallResult<R, F>>(),
            (value, isFailure) =>
                isFailure
                    ? CallResult<R, F>.Fail((F)value!)
                    : CallResult<R, F>.CreateSuccess((R)value!)
        );
    }

    private static void Validate<I, E, S, O, R>(ExchangeType type)
    {
        ValidateSegment<I>(type.RequestStream?.Item);
        ValidateSegment<E>(type.RequestStream?.End);
        ValidateSegment<S>(type.ResponseStream?.Start);
        ValidateSegment<O>(type.ResponseStream?.Item);
        ValidateSegment<R>(type.ResponseEnd);
    }

    private static void ValidateSegment<T>(PayloadType? segment)
    {
        if (segment == null ? typeof(T) != typeof(Unit) : segment is not PayloadType<T>)
            throw new ArgumentException($"Mismatched exchange segment: {segment?.Name ?? "Unit"}.");
    }

    internal object CreateRequest(IExchangeFactory factory) => create(factory);

    internal object? CreateResult(object? value, bool failure)
    {
        if (failure && Type.Failure == null)
            throw new InvalidOperationException("The response has no declared failure.");
        if (!failure && Type.ResponseEnd == null)
            value = default(Unit);
        return createResult == null ? value : createResult(value, failure);
    }
}

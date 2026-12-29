#nullable enable
using System;

namespace Typeport.Duplex;

public readonly struct CallResult<T, TFailure> : ICallResult
{
    private readonly T value;
    private readonly TFailure failure;

    private CallResult(T value, TFailure failure, bool isFailure)
    {
        this.value = value;
        this.failure = failure;
        IsFailure = isFailure;
    }

    public static CallResult<T, TFailure> CreateSuccess(T value) => new(value, default!, false);

    public static CallResult<T, TFailure> Fail(TFailure failure) => new(default!, failure, true);

    public bool IsFailure { get; }

    public T Value => !IsFailure ? value : throw new InvalidOperationException();

    public TFailure Failure => IsFailure ? failure : throw new InvalidOperationException();

    object? ICallResult.Payload => IsFailure ? failure : value;
}

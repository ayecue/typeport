#nullable enable
using System;

namespace Typeport.Typecast.Binary.Errors;

public sealed class EncodeException : Exception
{
    public EncodeException(EncodeFailure failure)
        : base(
            failure == EncodeFailure.OutOfRange
                ? "the value is outside the range allowed by the binary encoding"
                : "the minor written does not declare the value"
        )
    {
        Failure = failure;
    }

    public EncodeException(EncodeFailure failure, string message)
        : base(message)
    {
        Failure = failure;
    }

    public EncodeFailure Failure { get; }
}

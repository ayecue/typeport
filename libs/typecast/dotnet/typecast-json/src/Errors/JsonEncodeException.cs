#nullable enable
using System;

namespace Typeport.Typecast.Json.Errors;

public sealed class JsonEncodeException : Exception
{
    public JsonEncodeException(JsonEncodeFailure failure)
        : base($"a value couldn't be encoded: {DescribeFailure(failure)}")
    {
        Failure = failure;
    }

    public JsonEncodeFailure Failure { get; }

    private static string DescribeFailure(JsonEncodeFailure failure) =>
        failure switch
        {
            JsonEncodeFailure.NonFinite =>
                "a number is NaN or infinite, which JSON can't represent",
            _ => "the minor written does not declare the value",
        };
}

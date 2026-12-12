#nullable enable
using System;

namespace Typeport.Typecast.Json.Errors;

public sealed class JsonDecodeException : Exception
{
    public JsonDecodeException(string failure, JsonLocation location)
        : base($"{location}: {failure}")
    {
        Failure = failure;
        Location = location;
    }

    public string Failure { get; }

    public JsonLocation Location { get; }
}

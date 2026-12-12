#nullable enable
using System;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Errors;

public sealed class JsonValidationException : Exception
{
    public JsonValidationException(
        Requirement requirement,
        JsonLocation location,
        string description
    )
        : base($"{location}: {description}")
    {
        Requirement = requirement;
        Location = location;
    }

    public Requirement Requirement { get; }

    public JsonLocation Location { get; }
}

#nullable enable
using System;

namespace Typeport.Typecast.Json.Errors;

/// <summary><see cref="Path"/> is like <c>programs[1].name</c>; <see cref="Line"/> and <see cref="Column"/> start at 1.</summary>
public readonly struct JsonLocation : IEquatable<JsonLocation>
{
    public JsonLocation(string path, int line, int column)
    {
        Path = path;
        Line = line;
        Column = column;
    }

    public string Path { get; }

    public int Line { get; }

    public int Column { get; }

    public bool Equals(JsonLocation other) =>
        Path == other.Path && Line == other.Line && Column == other.Column;

    public override bool Equals(object? other) =>
        other is JsonLocation location && Equals(location);

    public override int GetHashCode() => HashCode.Combine(Path, Line, Column);

    public override string ToString()
    {
        var position = $"line {Line}, column {Column}";

        return Path.Length == 0 ? position : $"`{Path}` at {position}";
    }
}

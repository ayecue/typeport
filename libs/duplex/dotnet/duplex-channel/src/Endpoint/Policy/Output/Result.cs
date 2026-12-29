#nullable enable
namespace Typeport.Duplex.Integration;

/// <summary>Submission errors propagate as exceptions. Only Blocked permits a capacity retry.</summary>
public enum ControlResult
{
    Stale,
    Blocked,
    Committed,
}

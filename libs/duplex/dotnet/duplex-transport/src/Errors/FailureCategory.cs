#nullable enable
namespace Typeport.Duplex;

/// <summary>The local cause of a transport's end.</summary>
public enum FailureCategory
{
    Read,

    Write,

    /// <summary>The stream accepted the records, but could not deliver its buffer.</summary>
    Flush,

    /// <summary>The peer sent an invalid record boundary.</summary>
    Framing,

    Security,
}

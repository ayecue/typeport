namespace Typeport.Duplex;

/// <summary>Required on transport security when the driver declares a record capacity.</summary>
public interface IBatchOverhead
{
    /// <summary>Exact number of bytes added by Seal. Handshake records are already complete.</summary>
    int BatchOverhead { get; }
}

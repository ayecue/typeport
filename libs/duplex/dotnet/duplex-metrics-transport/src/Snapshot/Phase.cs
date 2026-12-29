#nullable enable
namespace Typeport.Duplex.Diagnostics.Network;

public enum TransportPhase
{
    Active,

    /// <summary>The gauges are those from the start of the cleanup.</summary>
    EndTransition,

    /// <summary>The sample is final. Its gauges are those from the start of the cleanup.</summary>
    End,

    /// <summary>The owner was collected without an end. The counters are its last ones.</summary>
    Detached,
}

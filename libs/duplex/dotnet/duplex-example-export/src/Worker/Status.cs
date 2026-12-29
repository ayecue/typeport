namespace Typeport.Duplex.Example.Export;

public enum WorkerStatus
{
    Running,

    /// <summary>Finishes outstanding reservations and submitted batches, then ends.</summary>
    InactiveTransition,

    Stopped,

    /// <summary>The platform has no threads. Read the metrics and the log directly.</summary>
    Unavailable,
}

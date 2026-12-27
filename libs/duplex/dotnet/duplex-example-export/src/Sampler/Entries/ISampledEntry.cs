namespace Typeport.Duplex.Example.Export;

internal interface ISampledEntry
{
    /// <summary>The last capture contained the final sample and all remaining events.</summary>
    bool IsDrained { get; }

    void Capture(ExportBatch batch, long time);
}

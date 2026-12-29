namespace Typeport.Duplex.Example.Export;

public interface IExportSink
{
    /// <summary>
    /// Runs on the export thread, where Unity's API is not available. May block or throw: a blocked sink only makes the
    /// samplers skip ticks, and a batch is not exported again after an exception. The worker reuses the batch afterwards.
    /// </summary>
    void Export(ExportBatch batch);
}

using System.IO;

namespace Typeport.Duplex.Example.Export;

/// <summary>Writes to a file or console on the export thread.</summary>
public sealed class WriterSink : IExportSink
{
    private readonly TextWriter writer;

    public WriterSink(TextWriter writer) => this.writer = writer;

    public void Export(ExportBatch batch)
    {
        BatchFormatter.Format(batch, writer.WriteLine);
        writer.Flush();
    }
}

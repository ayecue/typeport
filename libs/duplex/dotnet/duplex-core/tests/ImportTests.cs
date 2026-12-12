using Typeport.Duplex.TestSupport.Measure;
using Typeport.Duplex.TestSupport.Units;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public class ImportTests
{
    [Fact]
    public void ShouldWriteAnImportedTypeAtTheMinorOfItsSchemaThatTheProtocolMinorImports()
    {
        var normalize = new Normalize(new Length(3, Unit.Inch, 2));
        var writer = new BinaryWriter { Minor = 0 };

        NormalizeCodec.Write(writer, normalize);

        var reader = new BinaryReader(writer.ToArray()) { Minor = 0 };
        var read = NormalizeCodec.Read(reader);

        Assert.Equal(
            (3u, Unit.Inch, (byte)2),
            (read.Length.Value, read.Length.Unit, read.Length.Precision)
        );
        Assert.Equal(0, writer.Minor);
    }
}

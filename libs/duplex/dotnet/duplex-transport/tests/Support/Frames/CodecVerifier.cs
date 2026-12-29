using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal static class CodecVerifier
{
    public static T AssertEncoding<T>(
        string hex,
        T value,
        Action<BinaryWriter, T> write,
        Func<BinaryReader, T> read
    )
    {
        var bytes = Convert.FromHexString(hex);
        var writer = new BinaryWriter();
        write(writer, value);
        Assert.Equal(bytes, writer.ToArray());

        var reader = new BinaryReader(bytes);
        var decoded = read(reader);
        reader.VerifyEnd();
        var copy = new BinaryWriter();
        write(copy, decoded);
        Assert.Equal(bytes, copy.ToArray());
        return decoded;
    }
}

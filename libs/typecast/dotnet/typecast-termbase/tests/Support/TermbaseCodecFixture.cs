using Typeport.Typecast.Termbase.Read;
using Typeport.Typecast.Termbase.Write;

namespace Typeport.Typecast.Termbase.Tests.Support;

public static class TermbaseCodecFixture
{
    public static string Encode(Action<TermbaseWriter> write) =>
        Encode(write, TermbaseWriter.NewestMinor);

    public static string Encode(Action<TermbaseWriter> write, ushort minor)
    {
        var writer = new TermbaseWriter { Minor = minor };

        write(writer);

        return writer.Values + "|" + writer.Buffer;
    }

    public static T Decode<T>(Func<TermbaseReader, T> read, string text) =>
        Decode(read, text, TermbaseWriter.NewestMinor);

    public static T Decode<T>(Func<TermbaseReader, T> read, string text, ushort minor)
    {
        var separator = text.IndexOf('|');
        var reader = new TermbaseReader(text.Substring(0, separator), text.Substring(separator + 1))
        {
            Minor = minor,
        };
        var value = read(reader);

        reader.VerifyEnd();

        return value;
    }

    public static string CreateText(params ushort[] units)
    {
        return new string(units.Select(unit => (char)(0x4000 + unit)).ToArray());
    }
}

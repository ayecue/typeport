#nullable enable
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.Json.Values;

public sealed class JsonImportCodec<T> : IJsonCodec<T>
{
    private readonly IJsonCodec<T> inner;
    private readonly ushort[] minors;

    public JsonImportCodec(IJsonCodec<T> inner, params ushort[] minors)
    {
        this.inner = inner;
        this.minors = minors;
    }

    public void Write(JsonWriter writer, T value)
    {
        var importerMinor = writer.EnterImportMinor(minors);
        try
        {
            inner.Write(writer, value);
        }
        finally
        {
            writer.Minor = importerMinor;
        }
    }

    public T Read(JsonReader reader) => inner.Read(reader);
}

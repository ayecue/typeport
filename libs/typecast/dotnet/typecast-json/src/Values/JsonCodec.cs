#nullable enable
using System;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.Json.Values;

public sealed class JsonCodec<T> : IJsonCodec<T>
{
    private readonly Action<JsonWriter, T> write;
    private readonly Func<JsonReader, T> read;

    public JsonCodec(Action<JsonWriter, T> write, Func<JsonReader, T> read)
    {
        this.write = write;
        this.read = read;
    }

    public void Write(JsonWriter writer, T value) => write(writer, value);

    public T Read(JsonReader reader) => read(reader);
}

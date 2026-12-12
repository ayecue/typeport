#nullable enable
using System;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.Json.Values;

public interface IJsonCodec<T>
{
    void Write(JsonWriter writer, T value);

    T Read(JsonReader reader);
}

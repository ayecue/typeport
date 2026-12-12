#nullable enable
using Typeport.Typecast.Json.Read;

namespace Typeport.Typecast.Json.Values;

public interface IJsonKeyCodec<T>
{
    string GetText(T key);

    T ReadKey(JsonReader reader, string text);
}

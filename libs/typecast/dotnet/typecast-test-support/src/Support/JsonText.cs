using Typeport.Typecast.Json.Values;
using Typeport.Typecast.Json.Write;

namespace Typeport.Typecast.TestSupport.Support;

public static class JsonText
{
    public static string Write<T>(Action<JsonWriter, T> write, T value)
    {
        var writer = new JsonWriter();

        write(writer, value);

        return writer.GetText();
    }

    public static string Write<T>(IJsonCodec<T> codec, T value)
    {
        var writer = new JsonWriter();

        codec.Write(writer, value);

        return writer.GetText();
    }
}

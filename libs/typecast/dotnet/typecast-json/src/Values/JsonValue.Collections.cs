#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Numerics;
using System.Text;
using Typeport.Typecast.Json.Read;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Typecast.Json.Values;

public static partial class JsonValue
{
    public static readonly JsonStringKeyCodec StringKey = new();

    public static IJsonCodec<T?> CreateNullableValue<T>(IJsonCodec<T> inner)
        where T : struct =>
        new JsonCodec<T?>(
            (writer, value) =>
            {
                if (value.HasValue)
                {
                    inner.Write(writer, value.Value);
                }
                else
                {
                    writer.WriteNull();
                }
            },
            reader => TryReadNull(reader) ? null : inner.Read(reader)
        );

    public static IJsonCodec<T?> CreateNullableReference<T>(IJsonCodec<T> inner)
        where T : class =>
        new JsonCodec<T?>(
            (writer, value) =>
            {
                if (value != null)
                {
                    inner.Write(writer, value);
                }
                else
                {
                    writer.WriteNull();
                }
            },
            reader => TryReadNull(reader) ? null : inner.Read(reader)
        );

    public static IJsonCodec<IReadOnlyList<T>> CreateList<T>(IJsonCodec<T> item) =>
        new JsonCodec<IReadOnlyList<T>>(
            (writer, value) =>
            {
                writer.BeginArray();

                for (var index = 0; index < value.Count; index++)
                {
                    item.Write(writer, value[index]);
                }

                writer.EndArray();
            },
            reader =>
            {
                var items = new List<T>();
                var array = reader.BeginArray();

                while (reader.ReadNextItem(ref array))
                {
                    items.Add(item.Read(reader));
                }

                return items;
            }
        );

    public static IJsonCodec<IReadOnlyDictionary<K, V>> CreateRecord<K, V>(
        IJsonKeyCodec<K> key,
        IJsonCodec<V> value
    )
        where K : notnull =>
        new JsonCodec<IReadOnlyDictionary<K, V>>(
            (writer, entries) =>
            {
                writer.BeginObject();

                var versioned = key as IVersionedJsonKeyCodec<K>;
                if (entries is Dictionary<K, V> dictionary)
                {
                    foreach (var entry in dictionary)
                    {
                        writer.WriteKey(
                            versioned != null
                                ? versioned.GetText(entry.Key, writer.Minor)
                                : key.GetText(entry.Key)
                        );
                        value.Write(writer, entry.Value);
                    }
                }
                else
                {
                    foreach (var entry in entries)
                    {
                        writer.WriteKey(
                            versioned != null
                                ? versioned.GetText(entry.Key, writer.Minor)
                                : key.GetText(entry.Key)
                        );
                        value.Write(writer, entry.Value);
                    }
                }

                writer.EndObject();
            },
            reader =>
            {
                var entries = new Dictionary<K, V>();
                var scope = reader.BeginObject();

                while (reader.ReadNextKey(ref scope, out var text))
                {
                    entries[key.ReadKey(reader, text)] = value.Read(reader);
                }

                return entries;
            }
        );

    private static bool TryReadNull(JsonReader reader)
    {
        if (!reader.IsNull())
        {
            return false;
        }

        reader.ReadNull();

        return true;
    }
}

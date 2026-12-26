#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex.Internal.Definitions;

internal static class Metadata
{
    public static IReadOnlyList<Tag> CopyTags(IReadOnlyList<Tag>? tags) =>
        Array.AsReadOnly(
            tags?.Select(tag => new Tag(tag.Name, CopyValue(tag.Value))).ToArray()
                ?? Array.Empty<Tag>()
        );

    // Typedef represents structured tag values as nested dictionaries.
    private static object? CopyValue(object? value) =>
        value switch
        {
            IReadOnlyDictionary<string, object?> fields => new ReadOnlyDictionary<string, object?>(
                fields.ToDictionary(pair => pair.Key, pair => CopyValue(pair.Value))
            ),
            null or string or bool or char or Enum => value,
            sbyte or byte or short or ushort or int or uint or long or ulong => value,
            float or double or decimal => value,
            IEnumerable items => Array.AsReadOnly(
                items.Cast<object?>().Select(CopyValue).ToArray()
            ),
            _ => throw new ArgumentException($"Unsupported tag value: {value.GetType()}."),
        };
}

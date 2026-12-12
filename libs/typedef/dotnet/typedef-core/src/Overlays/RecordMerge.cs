#nullable enable
using System.Collections.Generic;

namespace Typeport.Typedef.Core.Overlays;

public static class RecordMerge
{
    public static IReadOnlyDictionary<TKey, TValue> Apply<TKey, TValue>(
        IReadOnlyDictionary<TKey, TValue> original,
        IReadOnlyDictionary<TKey, TValue> changes
    )
        where TKey : notnull
    {
        var result = new Dictionary<TKey, TValue>(original);

        foreach (var (key, value) in changes)
        {
            result[key] = value;
        }

        return result;
    }
}

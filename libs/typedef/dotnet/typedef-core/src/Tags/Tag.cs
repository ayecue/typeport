#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class Tag
{
    public Tag(string name, object? value = null)
    {
        Name = name;
        Value = value;
    }

    public string Name { get; }

    public object? Value { get; }

    public static Tag? Find(IReadOnlyList<Tag> tags, string name)
    {
        for (var index = 0; index < tags.Count; index++)
        {
            var tag = tags[index];
            if (tag.Name == name)
            {
                return tag;
            }
        }
        return null;
    }

    public static IEnumerable<Tag> FindAll(IReadOnlyList<Tag> tags, string name) =>
        tags.Where(tag => tag.Name == name);

    public override string ToString() => Value == null ? $"@{Name}" : $"@{Name}({Value})";
}

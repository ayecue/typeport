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

    public static Tag? Find(IReadOnlyList<Tag> tags, string name) =>
        tags.FirstOrDefault(tag => tag.Name == name);

    public static IEnumerable<Tag> FindAll(IReadOnlyList<Tag> tags, string name) =>
        tags.Where(tag => tag.Name == name);

    public override string ToString() => Value == null ? $"@{Name}" : $"@{Name}({Value})";
}

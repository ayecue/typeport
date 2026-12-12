#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class FieldType
{
    private readonly Func<object, object?> get;

    public FieldType(string name, Type type, IReadOnlyList<Tag> tags, Func<object, object?> get)
    {
        Name = name;
        Type = type;
        Tags = tags;
        this.get = get;
    }

    public string Name { get; }

    public Type Type { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public object? Get(object instance) => get(instance);

    public static FieldType? FindByTag(IReadOnlyList<FieldType> fields, string tag) =>
        fields.FirstOrDefault(field => Tag.Find(field.Tags, tag) != null);

    public override string ToString() => Name;
}

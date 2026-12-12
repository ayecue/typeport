#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class VariantType
{
    public VariantType(
        string name,
        Type type,
        IReadOnlyList<Tag> tags,
        IReadOnlyList<FieldType> fields
    )
    {
        Name = name;
        Type = type;
        Tags = tags;
        Fields = fields;
    }

    public string Name { get; }

    public Type Type { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public IReadOnlyList<FieldType> Fields { get; }

    public override string ToString() => Name;
}

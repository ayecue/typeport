#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class StructType
{
    private readonly Func<object?[], object> create;

    public StructType(
        string name,
        IReadOnlyList<Tag> tags,
        IReadOnlyList<FieldType> fields,
        Func<object?[], object> create
    )
    {
        Name = name;
        Tags = tags;
        Fields = fields;
        this.create = create;
    }

    public string Name { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public IReadOnlyList<FieldType> Fields { get; }

    public object Create(object?[] values) => create(values);

    public override string ToString() => Name;
}

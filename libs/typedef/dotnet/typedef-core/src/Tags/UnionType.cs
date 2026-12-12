#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class UnionType
{
    public UnionType(string name, IReadOnlyList<Tag> tags, IReadOnlyList<VariantType> variants)
    {
        Name = name;
        Tags = tags;
        Variants = variants;
    }

    public string Name { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public IReadOnlyList<VariantType> Variants { get; }

    public VariantType GetVariant(object value) =>
        Variants.First(variant => variant.Type == value.GetType());

    public override string ToString() => Name;
}

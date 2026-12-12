#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class MemberType
{
    public MemberType(string name, uint value, IReadOnlyList<Tag> tags)
    {
        Name = name;
        Value = value;
        Tags = tags;
    }

    public string Name { get; }

    public uint Value { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public override string ToString() => Name;
}

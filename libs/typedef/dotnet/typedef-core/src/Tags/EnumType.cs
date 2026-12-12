#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Typedef.Core.Tags;

public sealed class EnumType
{
    public EnumType(string name, IReadOnlyList<Tag> tags, IReadOnlyList<MemberType> members)
    {
        Name = name;
        Tags = tags;
        Members = members;
    }

    public string Name { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public IReadOnlyList<MemberType> Members { get; }

    public MemberType? GetMember(uint value) =>
        Members.FirstOrDefault(member => member.Value == value);

    public override string ToString() => Name;
}

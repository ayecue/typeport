#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Typeport.Duplex.Internal.Definitions;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex;

public sealed class MessageField
{
    public MessageField(string name, Type type, IReadOnlyList<Tag>? tags = null)
    {
        Name = name;
        Type = type;
        Tags = Metadata.CopyTags(tags);
    }

    public string Name { get; }

    public Type Type { get; }

    public IReadOnlyList<Tag> Tags { get; }

    // Unlike typeof applied to a generated type name, this accepts nullable reference types.
    public static MessageField Create<T>(string name, IReadOnlyList<Tag> tags) =>
        new MessageField(name, typeof(T), tags);

    public static MessageField? FindByTag(IReadOnlyList<MessageField> fields, string tag) =>
        fields.FirstOrDefault(field => Tag.Find(field.Tags, tag) != null);
}

#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Typeport.Duplex.Internal.Definitions;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex;

public sealed class MessageType
{
    public MessageType(
        string name,
        uint id,
        ushort since,
        Role sender,
        uint limit,
        ExchangeType? exchange,
        IReadOnlyList<Tag>? tags = null,
        IReadOnlyList<MessageField>? fields = null,
        bool isSnapshot = false
    )
    {
        Name = name;
        Id = id;
        Since = since;
        Sender = sender;
        Limit = limit;
        Exchange = exchange;
        IsSnapshot = isSnapshot;
        Tags = Metadata.CopyTags(tags);
        Fields = Array.AsReadOnly(fields?.ToArray() ?? Array.Empty<MessageField>());
    }

    public string Name { get; }

    public uint Id { get; }

    public ushort Since { get; }

    public Role Sender { get; }

    public uint Limit { get; }

    public ExchangeType? Exchange { get; }

    public bool HasResponse => Exchange != null;

    public bool HasStream => Exchange?.RequestStream != null || Exchange?.ResponseStream != null;

    public bool IsSnapshot { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public IReadOnlyList<MessageField> Fields { get; }

    public override string ToString() => Name;
}

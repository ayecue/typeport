#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Provider.Strategy;

/// <summary>The messages that the provider of a protocol sends.</summary>
public sealed class ProviderCatalog
{
    private readonly string channel;
    private readonly ushort major;
    private readonly IReadOnlyList<MessageType> types;

    public ProviderCatalog(ProtocolDefinition protocol)
    {
        channel = protocol.Channel;
        major = protocol.Version.Major;
        types = protocol.Messages[(int)Role.Client];
    }

    public bool Declares(MessageType type) =>
        type.Sender == Role.Provider && type.Id < types.Count && types[(int)type.Id] == type;

    public void ValidateNotification(MessageType type)
    {
        if (!Declares(type) || type.HasResponse || type.HasStream)
            throw new ArgumentException(
                $"{type} isn't a notification the client of \"{channel}\" handles",
                nameof(type)
            );
    }

    public void ValidateRequest(MessageType type)
    {
        if (!Declares(type) || !type.HasResponse)
            throw new ArgumentException(
                "Expected an outgoing request of this protocol.",
                nameof(type)
            );
    }

    public bool SupportsSnapshot(MessageType type, SendSession session) =>
        type.IsSnapshot
        && session.Major == major
        && type.Since <= session.Minor
        && Declares(type)
        && !type.HasResponse
        && !type.HasStream;
}

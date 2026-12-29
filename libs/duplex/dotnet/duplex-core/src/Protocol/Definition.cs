#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Typeport.Duplex.Internal.Definitions;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex;

public sealed class ProtocolDefinition
{
    public ProtocolDefinition(
        string channel,
        uint channelId,
        VersionNumber version,
        VersionNumber core,
        VersionInfo[] versions,
        IReadOnlyList<IReadOnlyList<MessageType>> messages,
        SecurityLevel? security,
        Flavour[] flavours,
        IReadOnlyList<Tag>? tags = null,
        bool? requiresSignedBatches = null,
        HandshakeType? handshake = null,
        Capabilities requiredCapabilities = Capabilities.None
    )
    {
        Channel = channel;
        ChannelId = channelId;
        Version = version;
        Core = core;
        Versions = Array.AsReadOnly(versions.ToArray());
        Messages = Array.AsReadOnly(
            messages.Select(row => Array.AsReadOnly(row.ToArray())).ToArray()
        );
        Security = security;
        RequiresSignedBatches = requiresSignedBatches;
        Handshake = handshake;
        RequiredCapabilities = requiredCapabilities;
        Flavours = new ReadOnlyDictionary<string, Flavour>(
            flavours.ToDictionary(flavour => flavour.Transport)
        );
        Tags = Metadata.CopyTags(tags);
    }

    public string Channel { get; }

    public uint ChannelId { get; }

    public VersionNumber Version { get; }

    public VersionNumber Core { get; }

    public IReadOnlyList<VersionInfo> Versions { get; }

    public IReadOnlyList<IReadOnlyList<MessageType>> Messages { get; }

    public Capabilities RequiredCapabilities { get; }

    public SecurityLevel? Security { get; }

    public HandshakeType? Handshake { get; }

    /// <summary>Null in code generated before 0.6, which does not specify it.</summary>
    public bool? RequiresSignedBatches { get; }

    public IReadOnlyDictionary<string, Flavour> Flavours { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public VersionInfo? GetVersion(ushort minor) => minor < Versions.Count ? Versions[minor] : null;

    public IEnumerable<PayloadType> GetPayloads()
    {
        if (Handshake?.Open != null)
            yield return Handshake.Open;
        if (Handshake?.Ack != null)
            yield return Handshake.Ack;
        if (Handshake?.Refusal != null)
            yield return Handshake.Refusal;

        foreach (var row in Messages)
        foreach (var message in row)
        {
            if (message.Exchange is not ExchangeType exchange)
                continue;
            if (exchange.RequestStream is StreamType request)
            {
                if (request.Start != null)
                    yield return request.Start;
                yield return request.Item;
                if (request.End != null)
                    yield return request.End;
            }
            if (exchange.ResponseStream is StreamType response)
            {
                if (response.Start != null)
                    yield return response.Start;
                yield return response.Item;
            }
            if (exchange.ResponseEnd != null)
                yield return exchange.ResponseEnd;
            if (exchange.Failure != null)
                yield return exchange.Failure;
        }
    }
}

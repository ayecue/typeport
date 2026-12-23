#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typedef.Core.Tags;

namespace Typeport.Duplex;

public abstract class Message
{
    public abstract MessageType GetMessageType();
}

public sealed class MessageType
{
    private readonly Action<Message, BinaryWriter> write;
    private readonly Func<BinaryReader, Message> read;
    private readonly Func<object?[], Message>? create;

    public MessageType(
        string name,
        uint id,
        ushort since,
        Role sender,
        uint limit,
        bool hasResponse,
        bool hasStream,
        Action<Message, BinaryWriter> write,
        Func<BinaryReader, Message> read,
        IReadOnlyList<Tag>? tags = null,
        IReadOnlyList<FieldType>? fields = null,
        Func<object?[], Message>? create = null
    )
    {
        Name = name;
        Id = id;
        Since = since;
        Sender = sender;
        Limit = limit;
        HasResponse = hasResponse;
        HasStream = hasStream;
        this.write = write;
        this.read = read;
        Tags = tags ?? Array.Empty<Tag>();
        Fields = fields ?? Array.Empty<FieldType>();
        this.create = create;
    }

    public string Name { get; }

    public uint Id { get; }

    public ushort Since { get; }

    public Role Sender { get; }

    public uint Limit { get; }

    public bool HasResponse { get; }

    public bool HasStream { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public IReadOnlyList<FieldType> Fields { get; }

    public void Write(Message message, BinaryWriter writer) => write(message, writer);

    public Message Read(BinaryReader reader) => read(reader);

    public Message Create(object?[] values) =>
        (create ?? throw new InvalidOperationException($"{Name} is made by its constructor only"))(
            values
        );

    public override string ToString() => Name;
}

public readonly struct VersionNumber : IEquatable<VersionNumber>
{
    public VersionNumber(ushort major, ushort minor)
    {
        Major = major;
        Minor = minor;
    }

    public ushort Major { get; }

    public ushort Minor { get; }

    public static VersionNumber CreateFromVersion(Version version) =>
        new VersionNumber(version.Major, version.Minor);

    public Version ToVersion() => new Version(Major, Minor);

    public VersionNumber SelectLowerMinor(VersionNumber other) =>
        new VersionNumber(Major, Math.Min(Minor, other.Minor));

    public bool Equals(VersionNumber other) => Major == other.Major && Minor == other.Minor;

    public override bool Equals(object? other) => other is VersionNumber version && Equals(version);

    public override int GetHashCode() => (Major << 16) | Minor;

    public override string ToString() => $"{Major}.{Minor}";
}

public sealed class VersionInfo
{
    public VersionInfo(uint fingerprint, string? deprecationNote, bool unsupported)
    {
        Fingerprint = fingerprint;
        DeprecationNote = deprecationNote;
        Unsupported = unsupported;
    }

    public uint Fingerprint { get; }

    public string? DeprecationNote { get; }

    public bool Unsupported { get; }
}

public enum SecurityLevel
{
    Encryption,
    Authentication,
}

public sealed class HealthCheck
{
    public static readonly HealthCheck Default = new HealthCheck(5000, 2, 3);

    public HealthCheck(uint interval, uint unhealthyThreshold, uint closeThreshold)
    {
        Interval = interval;
        UnhealthyThreshold = unhealthyThreshold;
        CloseThreshold = closeThreshold;
    }

    public uint Interval { get; }

    public uint UnhealthyThreshold { get; }

    public uint CloseThreshold { get; }

    public HealthCheck ApplyOverrides(
        uint? interval,
        uint? unhealthyThreshold,
        uint? closeThreshold
    ) =>
        new HealthCheck(
            interval ?? Interval,
            unhealthyThreshold ?? UnhealthyThreshold,
            closeThreshold ?? CloseThreshold
        );
}

public sealed class Flavour
{
    public Flavour(
        string transport,
        HealthCheck? healthCheck,
        uint? maxMessage,
        bool withoutHealthCheck = false
    )
    {
        Transport = transport;
        HealthCheck = healthCheck;
        MaxMessage = maxMessage;
        WithoutHealthCheck = withoutHealthCheck;
    }

    public string Transport { get; }

    public HealthCheck? HealthCheck { get; }

    public uint? MaxMessage { get; }

    public bool WithoutHealthCheck { get; }
}

public sealed class ProtocolDefinition
{
    public ProtocolDefinition(
        string channel,
        uint channelId,
        VersionNumber version,
        VersionNumber core,
        VersionInfo[] versions,
        MessageType[][] messages,
        SecurityLevel? security,
        Flavour[] flavours,
        IReadOnlyList<Tag>? tags = null,
        bool? requiresSignedBatches = null
    )
    {
        Channel = channel;
        ChannelId = channelId;
        Version = version;
        Core = core;
        Versions = versions;
        Messages = messages;
        Security = security;
        RequiresSignedBatches = requiresSignedBatches;
        Flavours = flavours.ToDictionary(flavour => flavour.Transport);
        Tags = tags ?? Array.Empty<Tag>();
    }

    public string Channel { get; }

    public uint ChannelId { get; }

    public VersionNumber Version { get; }

    public VersionNumber Core { get; }

    public IReadOnlyList<VersionInfo> Versions { get; }

    public IReadOnlyList<MessageType[]> Messages { get; }

    public SecurityLevel? Security { get; }

    /// <summary>Null in code generated before 0.6, which does not specify it.</summary>
    public bool? RequiresSignedBatches { get; }

    public IReadOnlyDictionary<string, Flavour> Flavours { get; }

    public IReadOnlyList<Tag> Tags { get; }

    public VersionInfo? GetVersion(ushort minor) => minor < Versions.Count ? Versions[minor] : null;
}

public abstract class Router
{
    public static readonly Router None = new EmptyRouter();

    public abstract void Notify(Message message);

    private sealed class EmptyRouter : Router
    {
        public override void Notify(Message message) { }
    }
}

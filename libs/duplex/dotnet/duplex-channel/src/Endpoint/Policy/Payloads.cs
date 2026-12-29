#nullable enable
using System;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

/// <summary>Converts the payloads of a handshake, which precede the negotiation of a minor.</summary>
internal sealed class HandshakePayloadCodec
{
    private readonly ChannelSettings settings;

    public HandshakePayloadCodec(ChannelSettings settings) => this.settings = settings;

    public byte[] Encode(PayloadType? type, object? value) => Encode(settings.Codec, type, value);

    public byte[] Encode(ChannelCodec codec, PayloadType? type, object? value)
    {
        if (type == null)
            return Array.Empty<byte>();
        var writer = new BinaryWriter();
        writer.Validate(settings.Validates);
        codec.EncodePayload(type, value, writer);
        return writer.ToArray();
    }

    public object? Decode(PayloadType? type, byte[] payload) =>
        Decode(settings.Codec, type, payload);

    public object? Decode(ChannelCodec codec, PayloadType? type, byte[] payload)
    {
        var reader = new BinaryReader(payload) { Validates = true };
        var value = type == null ? null : codec.DecodePayload(type, reader);
        reader.VerifyEnd();
        return value;
    }
}

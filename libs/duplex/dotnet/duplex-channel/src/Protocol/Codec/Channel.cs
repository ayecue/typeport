#nullable enable
using System;
using Typeport.Duplex.Integration;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ChannelCodec
{
    private readonly ProtocolBinding binding;
    private readonly IPayloadCodec codec;

    public ChannelCodec(ProtocolBinding binding, IPayloadCodec? codec)
    {
        this.binding = binding;
        this.codec = codec ?? BinaryPayloadCodec.Instance;
        binding.ValidateCodec(this.codec);
    }

    public bool IsBinary => codec == BinaryPayloadCodec.Instance;

    public ExchangeOperations GetExchange(MessageType type) => binding.GetMessage(type).Exchange!;

    public void EncodeMessage(MessageType type, Message message, BinaryWriter writer) =>
        codec.EncodeMessage(binding.GetMessage(type), message, writer);

    public Message DecodeMessage(MessageType type, BinaryReader body)
    {
        var message = codec.DecodeMessage(binding.GetMessage(type), body);
        if (message.GetMessageType() != type)
            throw new ArgumentException($"Codec returned a different message for {type.Name}.");
        return message;
    }

    public void EncodePayload(PayloadType type, object? value, BinaryWriter writer) =>
        codec.EncodePayload(binding.GetPayload(type), value, writer);

    public object? DecodePayload(PayloadType type, BinaryReader reader) =>
        codec.DecodePayload(binding.GetPayload(type), reader);

    public T DecodePayload<T>(PayloadType type, BinaryReader reader)
    {
        var operations = (PayloadOperations<T>)binding.GetPayload(type);
        return IsBinary
            ? operations.ReadValue(reader)
            : (T)codec.DecodePayload(operations, reader)!;
    }

    public void WriteSegment<T>(
        FrameEncoder encoder,
        FrameKind kind,
        uint id,
        PayloadType? type,
        T value
    )
    {
        var operations = type == null ? null : binding.GetPayload(type);
        try
        {
            encoder.WriteSegment(
                kind,
                id,
                writer =>
                {
                    if (IsBinary && operations is PayloadOperations<T> typed)
                        typed.WriteValue(value, writer);
                    else if (operations != null)
                        codec.EncodePayload(operations, value, writer);
                }
            );
        }
        catch (Exception error)
        {
            var converted = ChannelException.ConvertError(error);
            if (converted == error)
                throw;
            throw converted;
        }
    }
}

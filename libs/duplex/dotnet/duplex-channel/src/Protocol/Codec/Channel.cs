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

    public IPayloadCodec PayloadCodec => codec;

    public ProtocolBinding Binding => binding;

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

    public PayloadOperations GetPayload(PayloadType type) => binding.GetPayload(type);

    public void WriteSegment<T>(
        FrameEncoder encoder,
        FrameKind kind,
        uint id,
        PayloadType? type,
        T value
    ) =>
        WriteBoundSegment(encoder, kind, id, type == null ? null : binding.GetPayload(type), value);

    public void WriteStreamItem<T>(
        OutboxEncoder encoder,
        FrameKind kind,
        uint id,
        PayloadType? type,
        T value
    ) =>
        WriteBoundStreamItem(
            encoder,
            kind,
            id,
            type == null ? null : binding.GetPayload(type),
            value
        );

    public void EncodeBoundPayload<T>(PayloadOperations operations, T value, BinaryWriter writer)
    {
        try
        {
            if (IsBinary && operations is PayloadOperations<T> payload)
                payload.WriteValue(value, writer);
            else
                codec.EncodePayload(operations, value, writer);
        }
        catch (Exception error)
        {
            var exception = ChannelException.ConvertError(error);
            if (exception == error)
                throw;
            throw exception;
        }
    }

    public void WriteBoundSegment<T>(
        FrameEncoder encoder,
        FrameKind kind,
        uint id,
        PayloadOperations? operations,
        T value
    )
    {
        try
        {
            encoder.WriteSegment(
                kind,
                id,
                (channel: this, operations, value),
                static (state, writer) =>
                {
                    if (state.channel.IsBinary && state.operations is PayloadOperations<T> payload)
                        payload.WriteValue(state.value, writer);
                    else if (state.operations != null)
                        state.channel.codec.EncodePayload(state.operations, state.value, writer);
                }
            );
        }
        catch (Exception error)
        {
            var exception = ChannelException.ConvertError(error);
            if (exception == error)
                throw;
            throw exception;
        }
    }

    public void WriteBoundStreamItem<T>(
        OutboxEncoder encoder,
        FrameKind kind,
        uint id,
        PayloadOperations? operations,
        T value
    )
    {
        try
        {
            encoder.WriteStreamItem(
                kind,
                id,
                (channel: this, operations, value),
                static (state, writer) =>
                {
                    if (state.channel.IsBinary && state.operations is PayloadOperations<T> payload)
                        payload.WriteValue(state.value, writer);
                    else if (state.operations != null)
                        state.channel.codec.EncodePayload(state.operations, state.value, writer);
                }
            );
        }
        catch (Exception error)
        {
            var exception = ChannelException.ConvertError(error);
            if (exception == error)
                throw;
            throw exception;
        }
    }
}

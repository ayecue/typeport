#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace Typeport.Duplex;

/// <summary>Local operations for one generated definition. IDs are scoped to a receiver.</summary>
public sealed class ProtocolBinding
{
    private readonly Dictionary<MessageType, MessageOperations> messages;
    private readonly Dictionary<PayloadType, PayloadOperations> payloads;

    public ProtocolBinding(
        ProtocolDefinition definition,
        IEnumerable<MessageOperations> messages,
        IEnumerable<PayloadOperations> payloads
    )
    {
        Definition = definition ?? throw new ArgumentNullException(nameof(definition));
        this.messages = messages.ToDictionary(operation => operation.Type);
        this.payloads = payloads.ToDictionary(operation => operation.Type);

        var count = 0;
        if (definition.Messages.Count != 2)
            throw new ArgumentException("Expected one message catalog per receiver.");
        for (var receiver = 0; receiver < definition.Messages.Count; receiver++)
        {
            var row = definition.Messages[receiver];
            for (var index = 0; index < row.Count; index++)
            {
                var type = row[index];
                var sender = receiver == (int)Role.Client ? Role.Provider : Role.Client;
                if (type.Id != index || type.Sender != sender)
                    throw new ArgumentException($"Misplaced message: {type.Name}.");
                GetMessage(type);
                count++;
            }
        }
        var payloadSet = new HashSet<PayloadType>();
        foreach (var type in definition.GetPayloads())
        {
            GetPayload(type);
            if (!payloadSet.Add(type))
                throw new ArgumentException($"Repeated segment descriptor: {type.Name}.");
        }
        if (count != this.messages.Count || payloadSet.Count != this.payloads.Count)
            throw new ArgumentException("The binding includes operations outside its definition.");
    }

    public ProtocolDefinition Definition { get; }

    public MessageOperations GetMessage(MessageType type) =>
        messages.TryGetValue(type, out var operation)
            ? operation
            : throw new ArgumentException($"Unbound message: {type.Name}.", nameof(type));

    public PayloadOperations GetPayload(PayloadType type) =>
        payloads.TryGetValue(type, out var operation)
            ? operation
            : throw new ArgumentException($"Unbound payload: {type.Name}.", nameof(type));

    public void ValidateCodec(IPayloadCodec codec)
    {
        if (codec == null)
            throw new ArgumentNullException(nameof(codec));
        foreach (var type in messages.Keys)
            if (!codec.Supports(type))
                throw new ArgumentException($"Unsupported message: {type.Name}", nameof(codec));
        foreach (var type in payloads.Keys)
            if (!codec.Supports(type))
                throw new ArgumentException($"Unsupported payload: {type.Name}", nameof(codec));
    }
}

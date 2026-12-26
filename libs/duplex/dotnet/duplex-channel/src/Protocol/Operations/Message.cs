#nullable enable
using System;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex;

public abstract class MessageOperations
{
    private protected MessageOperations(MessageType type, ExchangeOperations? exchange)
    {
        if (type.Exchange != exchange?.Type)
            throw new ArgumentException($"Mismatched exchange for {type.Name}.", nameof(exchange));
        Type = type;
        Exchange = exchange;
    }

    public MessageType Type { get; }
    public ExchangeOperations? Exchange { get; }

    public abstract void Write(Message message, BinaryWriter writer);
    public abstract Message Read(BinaryReader reader);
    public abstract Message Create(object?[] values);
    public abstract object? GetField(Message message, int index);
}

public sealed class MessageOperations<T> : MessageOperations
    where T : Message
{
    private readonly Action<BinaryWriter, T> write;
    private readonly Func<BinaryReader, T> read;
    private readonly Func<object?[], T> create;
    private readonly Func<T, object?>[] fields;

    public MessageOperations(
        MessageType type,
        Action<BinaryWriter, T> write,
        Func<BinaryReader, T> read,
        Func<object?[], T> create,
        ExchangeOperations? exchange = null,
        params Func<T, object?>[] fields
    )
        : base(type, exchange)
    {
        this.write = write ?? throw new ArgumentNullException(nameof(write));
        this.read = read ?? throw new ArgumentNullException(nameof(read));
        this.create = create ?? throw new ArgumentNullException(nameof(create));
        this.fields = (Func<T, object?>[])fields.Clone();
        if (fields.Length != type.Fields.Count || Array.IndexOf(this.fields, null) >= 0)
            throw new ArgumentException(
                $"Missing or extra getters for {type.Name}.",
                nameof(fields)
            );
    }

    public override void Write(Message message, BinaryWriter writer) => write(writer, (T)message);

    public override Message Read(BinaryReader reader) => read(reader);

    public override Message Create(object?[] values) => create(values);

    public override object? GetField(Message message, int index) => fields[index]((T)message);
}

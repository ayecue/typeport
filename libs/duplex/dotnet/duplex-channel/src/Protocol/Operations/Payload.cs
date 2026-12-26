#nullable enable
using System;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex;

public abstract class PayloadOperations
{
    private protected PayloadOperations(PayloadType type) =>
        Type = type ?? throw new ArgumentNullException(nameof(type));

    public PayloadType Type { get; }
    public abstract void Write(object? value, BinaryWriter writer);
    public abstract object? Read(BinaryReader reader);
}

public sealed class PayloadOperations<T> : PayloadOperations
{
    private readonly Action<BinaryWriter, T> write;
    private readonly Func<BinaryReader, T> read;

    public PayloadOperations(
        PayloadType<T> type,
        Action<BinaryWriter, T> write,
        Func<BinaryReader, T> read
    )
        : base(type)
    {
        this.write = write ?? throw new ArgumentNullException(nameof(write));
        this.read = read ?? throw new ArgumentNullException(nameof(read));
    }

    public override void Write(object? value, BinaryWriter writer) => write(writer, (T)value!);

    public override object? Read(BinaryReader reader) => read(reader);

    public void WriteValue(T value, BinaryWriter writer) => write(writer, value);

    public T ReadValue(BinaryReader reader) => read(reader);
}

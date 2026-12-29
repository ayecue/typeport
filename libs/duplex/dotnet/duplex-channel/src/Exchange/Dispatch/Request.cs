#nullable enable
using System;
using System.Buffers;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class Inbound<I, E, S, O, R> : Inbound, IRequestContext<R>
{
    private readonly ItemReader<I, E>? reader;
    private readonly ItemWriter<O, S>? writer;
    private ResponseBuilder<R>? builder;
    private ulong count;

    public Inbound(ExchangeStore store, MessageType type, uint id, MessageType? remoteType = null)
        : base(store, type, id, remoteType)
    {
        if (Descriptor.RequestStream is StreamType request)
            reader = new ItemReader<I, E>(this, request);
        if (Descriptor.ResponseStream is StreamType response)
            writer = new ItemWriter<O, S>(this, response, true);
    }

    public override bool IsWaitingForCredit => writer?.IsWaitingForCredit == true;
    protected override bool NeedsCompletionError =>
        Volatile.Read(ref builder) != null || writer != null || reader != null;
    protected override ReceiveWindow? Window => reader?.Window;

    public override IRequestContext<T> GetContext<T>() => (IRequestContext<T>)(object)this;

    public override IStreamReader<T, U> GetReader<T, U>() => (IStreamReader<T, U>)(object)reader!;

    public override IResponseWriter<T, U> GetWriter<T, U>() =>
        (IResponseWriter<T, U>)(object)writer!;

    public ValueTask<R> RespondWith(Func<R> build)
    {
        var current = Volatile.Read(ref builder);
        if (current == null)
        {
            var created = new ResponseBuilder<R>(this);
            current = Interlocked.CompareExchange(ref builder, created, null) ?? created;
        }
        return current.Build(build);
    }

    public override void Grant(uint amount) => writer?.Grant(amount);

    public override bool NeedsStart()
    {
        writer?.ValidateEnd();
        return writer != null && !writer.HasStarted;
    }

    protected override void Read(Frame frame)
    {
        var stream = Descriptor.RequestStream!;
        if (frame.Kind == FrameKind.MessageItems)
        {
            ReadPacked(stream, frame.Body!, (int)frame.Count);
            return;
        }
        var body = new SegmentReader(this, frame.Body!, RemoteType);
        if (frame.Kind == FrameKind.MessageEnd)
        {
            body.ValidateEnd(stream, count);
            var value = body.ReadMigrated<E>(FrameKind.MessageEnd, stream.End);
            if (CanReceive)
                reader!.Finish(value);
        }
        else
        {
            var item = body.ReadMigratedItem<I>(FrameKind.MessageItem, stream, ++count);
            if (CanReceive)
                reader!.Push(item);
        }
    }

    private void ReadPacked(StreamType stream, BinaryReader source, int itemCount)
    {
        var settings = Store.Settings;
        var migration = Store.Session?.Migration;
        var validates = settings.ValidatesInput;
        var limit = RemoteType.Limit;
        var maxItems = stream.MaxItems;
        var payload =
            migration == null ? (PayloadOperations<I>)settings.Codec.GetPayload(stream.Item) : null;
        var olderPayloadType = migration != null ? RemoteType.Exchange?.RequestStream?.Item : null;
        var isBinary = settings.Codec.IsBinary;
        var rented = ArrayPool<I>.Shared.Rent(itemCount);
        var decoded = 0;
        try
        {
            for (var index = 0; index < itemCount; index++)
            {
                var length = source.ReadLength();
                var itemStart = source.Offset;
                var itemEnd = itemStart + length;
                source.Offset = itemEnd;

                if (validates)
                {
                    if (length > limit)
                        throw ChannelException.CreateInvalid(
                            new Violation(Array.Empty<uint>(), Requirement.Limit)
                        );
                    if (maxItems is uint maximum && count + 1 > maximum)
                        throw ChannelException.CreateInvalid(
                            new Violation(Array.Empty<uint>(), Requirement.MaxLength)
                        );
                }

                var itemReader = new BinaryReader(source.Buffer, itemStart, itemEnd)
                {
                    Minor = source.Minor,
                    Validates = validates,
                };
                I value;
                if (migration != null)
                {
                    var raw =
                        olderPayloadType == null
                            ? default(Unit)
                            : Store.Session!.OlderCodec!.DecodePayload(
                                olderPayloadType,
                                itemReader
                            );
                    itemReader.VerifyEnd();
                    var converted = migration.ConvertInboundSegment(
                        FrameKind.MessageItem,
                        RemoteType,
                        raw
                    );
                    value = converted == null ? default! : (I)converted;
                }
                else
                {
                    value = isBinary
                        ? payload!.ReadValue(itemReader)
                        : settings.Codec.DecodePayload<I>(stream.Item, itemReader);
                    itemReader.VerifyEnd();
                }
                count++;
                rented[decoded++] = value;
                if (!CanReceive)
                    return;
            }
            if (CanReceive)
                reader!.PushRange(rented, decoded);
        }
        finally
        {
            ArrayPool<I>.Shared.Return(rented, clearArray: true);
        }
    }

    protected override void StopOutput(Exception error)
    {
        Volatile.Read(ref builder)?.Close(error);
        writer?.Close(error);
    }

    protected override void FailInput(Exception error) => reader?.Fail(error);
}

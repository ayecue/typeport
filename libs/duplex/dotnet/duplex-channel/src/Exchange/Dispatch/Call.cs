#nullable enable
using System;
using System.Buffers;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class Outbound<I, E, S, O, R>
    : Outbound,
        IDuplexCall<I, E, S, O, R>,
        IUpload<I, E, R>
{
    private readonly TaskCompletionSource<R> result = Operation<R>.CreateSource();
    private readonly TaskCompletionSource<S>? start;
    private readonly ItemWriter<I, E>? writer;
    private readonly ItemReader<O, R>? reader;
    private ulong count;
    private bool started;

    public Outbound(ExchangeStore store, MessageType type, CancellationToken cancellation)
        : base(store, type, cancellation)
    {
        if (Descriptor.RequestStream is StreamType request)
            writer = new ItemWriter<I, E>(this, request, false);
        if (Descriptor.ResponseStream is StreamType response)
        {
            reader = new ItemReader<O, R>(this, response, result);
            start = Operation<S>.CreateSource();
        }
    }

    public override bool IsWaitingForCredit => writer?.IsWaitingForCredit == true;
    protected override bool HasOpenWriter => writer != null;
    protected override ReceiveWindow? Window => reader?.Window;
    public Task<R> Result => result.Task;
    public Task<S> Start => start!.Task;
    public IStreamWriter<I, E> Writer => writer!;

    public ValueTask<StreamItem<O>> ReadAsync() => reader!.ReadAsync();

    public override void Grant(uint amount)
    {
        if (CanWrite)
            writer?.Grant(amount);
    }

    public override void StopWriter(Exception error) => writer?.Close(error);

    protected override void Fail(Exception error)
    {
        reader?.Fail(error);
        if (error is OperationCanceledException cancelError)
        {
            start?.TrySetCanceled(cancelError.CancellationToken);
            result.TrySetCanceled(cancelError.CancellationToken);
        }
        else
        {
            start?.TrySetException(error);
            result.TrySetException(error);
        }
    }

    protected override void Deliver(Frame frame)
    {
        var stream = Descriptor.ResponseStream;
        if (frame.Kind == FrameKind.ResponseItems && stream != null && started)
        {
            DeliverPacked(stream, frame.Body!, (int)frame.Count);
            return;
        }
        var body = new SegmentReader(this, frame.Body!);
        switch (frame.Kind)
        {
            case FrameKind.ResponseStart when stream != null && !started:
                var header = body.ReadMigrated<S>(FrameKind.ResponseStart, stream.Start);
                if (!IsEnded)
                {
                    started = true;
                    start!.TrySetResult(header);
                }
                return;
            case FrameKind.ResponseItem when started:
                var item = body.ReadMigratedItem<O>(FrameKind.ResponseItem, stream!, ++count);
                if (!IsEnded)
                    reader!.Push(item);
                return;
            case FrameKind.ResponseEnd when stream == null || started:
                body.ValidateEnd(stream, count);
                Finish(
                    body.ReadMigratedObject(FrameKind.ResponseEnd, Descriptor.ResponseEnd),
                    false
                );
                return;
            case FrameKind.Failure when Descriptor.Failure != null:
                Finish(body.ReadMigratedObject(FrameKind.Failure, Descriptor.Failure), true);
                return;
            default:
                throw ChannelException.CreateRejection(ErrorCode.MalformedMessage);
        }
    }

    private void DeliverPacked(StreamType stream, BinaryReader source, int itemCount)
    {
        var settings = Store.Settings;
        var migration = Store.Session?.Migration;
        var validates = settings.ValidatesInput;
        var limit = Type.Limit;
        var maxItems = stream.MaxItems;
        var payload =
            migration == null ? (PayloadOperations<O>)settings.Codec.GetPayload(stream.Item) : null;
        var olderType = migration?.ResolveOlderType(Type);
        var olderPayloadType = olderType?.Exchange?.ResponseStream?.Item;
        var isBinary = settings.Codec.IsBinary;
        var rented = ArrayPool<O>.Shared.Rent(itemCount);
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
                O value;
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
                        FrameKind.ResponseItem,
                        olderType!,
                        raw
                    );
                    value = converted == null ? default! : (O)converted;
                }
                else
                {
                    value = isBinary
                        ? payload!.ReadValue(itemReader)
                        : settings.Codec.DecodePayload<O>(stream.Item, itemReader);
                    itemReader.VerifyEnd();
                }
                count++;
                rented[decoded++] = value;
                if (IsEnded)
                    return;
            }
            if (!IsEnded)
                reader!.PushRange(rented, decoded);
        }
        finally
        {
            ArrayPool<O>.Shared.Return(rented, clearArray: true);
        }
    }

    private void Finish(object? payload, bool failure)
    {
        if (IsEnded)
            return;
        var value = (R)Store.Settings.Codec.GetExchange(Type).CreateResult(payload, failure)!;
        if (IsEnded)
            return;
        Complete();
        if (reader == null)
            result.TrySetResult(value);
        else
        {
            if (!started)
                start!.TrySetException(
                    new InvalidOperationException("The response failed before the stream started.")
                );
            reader.Finish(value);
        }
    }
}

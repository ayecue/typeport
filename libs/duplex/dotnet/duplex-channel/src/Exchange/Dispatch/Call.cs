#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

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
        var body = new SegmentReader(this, frame.Body!);
        switch (frame.Kind)
        {
            case FrameKind.ResponseStart when stream != null && !started:
                var header = body.Read<S>(stream.Start);
                if (!IsEnded)
                {
                    started = true;
                    start!.TrySetResult(header);
                }
                return;
            case FrameKind.ResponseItem when started:
                var item = body.ReadItem<O>(stream!, ++count);
                if (!IsEnded)
                    reader!.Push(item);
                return;
            case FrameKind.ResponseEnd when stream == null || started:
                body.ValidateEnd(stream, count);
                Finish(body.Read(Descriptor.ResponseEnd), false);
                return;
            case FrameKind.Failure when Descriptor.Failure != null:
                Finish(body.Read(Descriptor.Failure), true);
                return;
            default:
                throw ChannelException.CreateRejection(ErrorCode.MalformedMessage);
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

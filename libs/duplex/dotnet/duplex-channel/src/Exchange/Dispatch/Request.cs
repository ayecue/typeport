#nullable enable
using System;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class Inbound<I, E, S, O, R> : Inbound, IRequestContext<R>
{
    private readonly ItemReader<I, E>? reader;
    private readonly ItemWriter<O, S>? writer;
    private readonly ResponseBuilder<R> builder;
    private ulong count;

    public Inbound(ExchangeStore store, MessageType type, uint id)
        : base(store, type, id)
    {
        if (Descriptor.RequestStream is StreamType request)
            reader = new ItemReader<I, E>(this, request);
        if (Descriptor.ResponseStream is StreamType response)
            writer = new ItemWriter<O, S>(this, response, true);
        builder = new ResponseBuilder<R>(this);
    }

    public override bool IsWaitingForCredit => writer?.IsWaitingForCredit == true;
    protected override ReceiveWindow? Window => reader?.Window;

    public override IRequestContext<T> GetContext<T>() => (IRequestContext<T>)(object)this;

    public override IStreamReader<T, U> GetReader<T, U>() => (IStreamReader<T, U>)(object)reader!;

    public override IResponseWriter<T, U> GetWriter<T, U>() =>
        (IResponseWriter<T, U>)(object)writer!;

    public ValueTask<R> RespondWith(Func<R> build) => builder.Build(build);

    public override void Grant(uint amount) => writer?.Grant(amount);

    public override bool NeedsStart()
    {
        writer?.ValidateEnd();
        return writer != null && !writer.HasStarted;
    }

    protected override void Read(Frame frame)
    {
        var stream = Descriptor.RequestStream!;
        var body = new SegmentReader(this, frame.Body!);
        if (frame.Kind == FrameKind.MessageEnd)
        {
            body.ValidateEnd(stream, count);
            var value = body.Read<E>(stream.End);
            if (CanReceive)
                reader!.Finish(value);
        }
        else
        {
            var item = body.ReadItem<I>(stream, ++count);
            if (CanReceive)
                reader!.Push(item);
        }
    }

    protected override void StopOutput(Exception error)
    {
        builder.Close(error);
        writer?.Close(error);
    }

    protected override void FailInput(Exception error) => reader?.Fail(error);
}

#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ResponseBuilder<R> : WriteWork
{
    private readonly Operation<R> operation = new();
    private int buildGuard;
    private Func<R>? build;
    private R result = default!;

    public ResponseBuilder(Inbound request)
        : base(request) { }

    public override bool IsBuilder => true;

    public ValueTask<R> Build(Func<R> builder)
    {
        if (Interlocked.Exchange(ref buildGuard, 1) != 0)
            return new ValueTask<R>(
                Task.FromException<R>(ChannelException.CreateRejection(ErrorCode.Cancellation))
            );
        if (!Entry.Store.Hub.IsCurrent)
            return operation.Post(Entry.Store.Hub, () => Begin(builder));
        operation.TryStart();
        Begin(builder);
        return operation.GetResult(Entry.Store.Hub);
    }

    private void Begin(Func<R> builder)
    {
        if (!((Inbound)Entry).CanRespond)
        {
            Fail(ChannelException.CreateRejection(ErrorCode.Cancellation));
            return;
        }
        build = builder;
        Submit();
    }

    protected override void Encode(FrameEncoder encoder)
    {
        var value = build!();
        if (Entry.CanWrite)
            result = value;
    }

    public override void Commit()
    {
        build = null;
        operation.Complete(result);
        result = default!;
    }

    public override void Fail(Exception error)
    {
        build = null;
        operation.Fail(error);
    }

    public void Close(Exception error)
    {
        Withdraw();
        Fail(error);
    }
}

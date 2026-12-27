#nullable enable
using System;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ResponseTerminal : WriteWork
{
    private readonly Inbound request;
    private object? value;
    private bool failure;
    private bool sendStart;

    public ResponseTerminal(Inbound request)
        : base(request) => this.request = request;

    public void Send(object? result)
    {
        try
        {
            if (result is ICallResult callResult)
            {
                failure = callResult.IsFailure;
                value = callResult.Payload;
            }
            else
                value = result;
            sendStart = !failure && request.NeedsStart();
        }
        catch (Exception error)
        {
            Fail(error);
            return;
        }
        if (request.CanWrite)
            Submit();
    }

    protected override void Encode(FrameEncoder encoder)
    {
        var codec = request.Store.Settings.Codec;
        if (sendStart)
        {
            codec.WriteSegment(encoder, FrameKind.ResponseStart, request.Id, null, default(Unit));
            return;
        }
        var type = failure ? request.Descriptor.Failure : request.Descriptor.ResponseEnd;
        codec.WriteSegment(
            encoder,
            failure ? FrameKind.Failure : FrameKind.ResponseEnd,
            request.Id,
            type,
            value
        );
    }

    public override void Commit()
    {
        if (sendStart)
        {
            sendStart = false;
            Submit();
            return;
        }
        value = null;
        request.Complete();
    }

    public override void Fail(Exception error)
    {
        value = null;
        request.Reject(error, ErrorCode.HandlerFailure);
    }
}

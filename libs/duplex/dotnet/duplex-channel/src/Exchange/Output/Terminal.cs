#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ResponseTerminal : WriteWork
{
    private readonly Inbound request;
    private object? value;
    private bool failure;
    private bool sendStart;
    private bool intercepted;
    private object? interceptedStart;
    private IReadOnlyList<object?>? interceptedItems;
    private int interceptedItemIndex;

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

    public void SendIntercepted(object? result, bool failure)
    {
        intercepted = true;
        this.failure = failure;
        value = result;
        sendStart = false;
        if (request.CanWrite)
            Submit();
    }

    public void SendInterceptedStream(object? start, IReadOnlyList<object?> items, object? end)
    {
        intercepted = true;
        failure = false;
        interceptedStart = start;
        interceptedItems = items;
        interceptedItemIndex = 0;
        value = end;
        sendStart = request.Descriptor.ResponseStream != null;
        if (request.CanWrite)
            Submit();
    }

    protected override void Encode(FrameEncoder encoder)
    {
        var session = request.Store.Session;
        var migration = session?.Migration;
        if (intercepted && migration != null)
        {
            var olderCodec = session!.OlderCodec!;
            if (sendStart)
            {
                olderCodec.WriteSegment(
                    encoder,
                    FrameKind.ResponseStart,
                    request.Id,
                    request.RemoteType.Exchange?.ResponseStream?.Start,
                    interceptedStart
                );
                return;
            }
            if (interceptedItems != null && interceptedItemIndex < interceptedItems.Count)
            {
                olderCodec.WriteSegment(
                    encoder,
                    FrameKind.ResponseItem,
                    request.Id,
                    request.RemoteType.Exchange?.ResponseStream?.Item,
                    interceptedItems[interceptedItemIndex]
                );
                return;
            }
            var rawType = failure
                ? request.RemoteType.Exchange?.Failure
                : request.RemoteType.Exchange?.ResponseEnd;
            olderCodec.WriteSegment(
                encoder,
                failure ? FrameKind.Failure : FrameKind.ResponseEnd,
                request.Id,
                rawType,
                value
            );
            return;
        }

        if (migration != null)
        {
            var olderCodec = session!.OlderCodec!;
            var olderType = migration.ResolveOlderType(request.Type);
            if (sendStart)
            {
                var startVal = migration.ConvertOutboundSegment(
                    FrameKind.ResponseStart,
                    request.Type,
                    default(Unit)
                );
                olderCodec.WriteSegment(
                    encoder,
                    FrameKind.ResponseStart,
                    request.Id,
                    olderType.Exchange?.ResponseStream?.Start,
                    startVal
                );
                return;
            }
            var kind = failure ? FrameKind.Failure : FrameKind.ResponseEnd;
            var olderPayloadType = failure
                ? olderType.Exchange?.Failure
                : olderType.Exchange?.ResponseEnd;
            var converted = migration.ConvertOutboundSegment(kind, request.Type, value);
            olderCodec.WriteSegment(encoder, kind, request.Id, olderPayloadType, converted);
            return;
        }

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
        if (interceptedItems != null && interceptedItemIndex < interceptedItems.Count)
        {
            interceptedItemIndex++;
            Submit();
            return;
        }
        value = null;
        interceptedStart = null;
        interceptedItems = null;
        request.Complete();
    }

    public override void Fail(Exception error)
    {
        value = null;
        interceptedStart = null;
        interceptedItems = null;
        request.Reject(error, ErrorCode.HandlerFailure);
    }
}

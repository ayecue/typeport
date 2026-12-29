#nullable enable
using System;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Integration;

public sealed partial class EndpointRoute
{
    private CapacityWait? wait;
    private long? activeFrame;

    public bool QueriesDriver => transport.Writer.QueriesDriver;

    private bool CanWrite => registration?.IsRoutable == true && transport.EndReason == null;

    private SliceRoute GetRoute(uint connection) => new(role, channel, connection);

    public void SetCapacityHandler(Action resume, Func<bool> needsCapacity)
    {
        transport.Hub.VerifyOwner();
        if (wait != null || attached)
            throw new InvalidOperationException("Configure capacity once before attachment.");
        wait = transport.Writer.CreateEndpointWait(resume, needsCapacity);
    }

    private CapacityWait Wait =>
        wait ?? throw new InvalidOperationException("Missing endpoint capacity handler.");

    public void ScheduleCapacityCheck()
    {
        transport.Hub.VerifyOwner();
        if (CanWrite)
            Wait.Schedule();
    }

    public void CancelCapacityCheck()
    {
        transport.Hub.VerifyOwner();
        wait?.Dispose();
    }

    public bool HasCapacity()
    {
        transport.Hub.VerifyOwner();
        return CanWrite && transport.Writer.HasCapacity(Wait) && CanWrite;
    }

    public bool TryBegin(
        uint connection,
        ushort minor,
        long maxFrame,
        bool waitsForTurn,
        OutboxEncoder scratch,
        out FrameTransaction frame
    )
    {
        transport.Hub.VerifyOwner();
        frame = default;
        if (!CanWrite)
            return false;
        var writer = transport.Writer;
        var target = writer.TryBegin(
            waitsForTurn ? Wait : null,
            GetRoute(connection),
            minor,
            maxFrame
        );
        if (target == null)
            return false;
        // Reading the driver's queued bytes can detach and replace this route.
        if (!CanWrite)
        {
            writer.CancelFrame(writer.FrameNumber);
            return false;
        }
        activeFrame = writer.FrameNumber;
        scratch.Reset(minor);
        frame = new FrameTransaction(this, writer.FrameNumber, scratch);
        return true;
    }

    internal void VerifyFrame(long number)
    {
        transport.Hub.VerifyOwner();
        if (!CanWrite || activeFrame != number || transport.Writer.FrameNumber != number)
            throw ChannelException.CreateUnavailable();
    }

    internal void CommitFrame(long number, FrameEncoder scratch)
    {
        activeFrame = null;
        transport.Writer.CommitFrame(number, scratch);
    }

    internal void CommitStreamItem(long number, byte itemKind, uint id, byte[] body, int length)
    {
        activeFrame = null;
        transport.Writer.CommitStreamItem(number, itemKind, id, body, length);
    }

    internal void CancelFrame(long number)
    {
        if (activeFrame != number)
            return;
        activeFrame = null;
        transport.Writer.CancelFrame(number);
    }

    internal void AcceptBuilder() => transport.Writer.AcceptBuilder();

    internal void ScheduleFlush()
    {
        if (CanWrite)
            transport.Writer.ScheduleFlush();
    }

    public void RequestPromptFlush()
    {
        transport.Hub.VerifyOwner();
        if (CanWrite)
            transport.Writer.RequestPromptFlush();
    }

    public void FlushAll()
    {
        transport.Hub.VerifyOwner();
        if (CanWrite)
            transport.Writer.FlushAll();
    }

    public void Release(uint connection)
    {
        transport.Hub.VerifyOwner();
        if (registration != null)
            transport.Writer.Release(GetRoute(connection));
    }
}

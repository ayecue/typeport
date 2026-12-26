#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Protocol;
using Typeport.Typecast.Stream.Read;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class FragmentReceiver
{
    private readonly EndpointDispatch dispatch;
    private readonly FrameLimits limits;
    private readonly ChunkAssembler fragments = new();
    private ChunkAssembler? handshakeFragments;
    private FragmentMark? mark;

    public FragmentReceiver(EndpointDispatch dispatch, FrameLimits limits)
    {
        this.dispatch = dispatch;
        this.limits = limits;
    }

    public void Clear()
    {
        fragments.Clear();
        handshakeFragments = null;
        ReleaseMark();
    }

    private void ReleaseMark()
    {
        if (mark == null)
            return;
        var position = mark;
        mark = null;
        dispatch.Release(position);
    }

    public void Receive(
        SliceReceiver receiver,
        ChannelLifecycle sessions,
        uint connection,
        byte core,
        BinaryReader content,
        bool ends
    )
    {
        if (connection == 0)
        {
            ReceiveHandshake(receiver, core, content, ends);
            return;
        }
        var session = sessions.GetSession();
        if (
            core != SupportedCore.Version.Major
            || session?.Connection != connection
            || !sessions.IsCurrent(session)
        )
            return;
        var isNotification = false;
        FrameHead? refusedHead = null;
        var outcome = fragments.Add(
            content.Buffer.AsSpan(content.Offset, content.UnreadLength),
            ends,
            () =>
            {
                var head = FrameReader.ReadHead(content);
                if (head != null && limits.Allows(head.Value.Kind, head.Value.Length))
                {
                    isNotification = head.Value.Kind == FrameKind.Message && head.Value.Id == null;
                    return head.Value.GetBufferLimit();
                }
                refusedHead = head;
                return null;
            }
        );
        switch (outcome.Kind)
        {
            case ChunkOutcomeKind.Incomplete:
                if (isNotification)
                {
                    mark = dispatch.Reserve();
                }
                return;
            case ChunkOutcomeKind.Refusal:
                ReleaseMark();
                if (refusedHead is FrameHead head)
                {
                    limits.Refuse(sessions, connection, head.Kind, head.Id);
                }
                return;
        }
        var frames = outcome.Bytes!;
        var position = mark;
        mark = null;
        try
        {
            receiver.ReadFrames(
                new FrameReader(frames, 0, frames.Length),
                connection,
                core,
                position
            );
        }
        finally
        {
            if (position != null)
                dispatch.Release(position);
        }
    }

    private void ReceiveHandshake(
        SliceReceiver receiver,
        byte core,
        BinaryReader content,
        bool ends
    )
    {
        handshakeFragments ??= new();
        var handshake = handshakeFragments.Add(
            content.Buffer.AsSpan(content.Offset, content.UnreadLength),
            ends,
            () =>
            {
                var header = FrameReader.ReadHead(content);
                return header is FrameHead control && FrameLayout.IsControl(control.Kind)
                    ? control.GetBufferLimit()
                    : null;
            }
        );
        if (handshake.Kind == ChunkOutcomeKind.Complete)
        {
            var bytes = handshake.Bytes!;
            receiver.ReadFrames(new FrameReader(bytes, 0, bytes.Length), 0, core);
        }
    }
}

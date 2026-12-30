#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Protocol;
using Typeport.Typecast.Binary.Errors;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class SliceReceiver
{
    private readonly ChannelLifecycle sessions;
    private readonly FragmentReceiver fragments;
    private readonly FrameLimits limits;
    private readonly FrameDispatcher dispatcher;
    private readonly Action recordMalformedSlice;

    public SliceReceiver(
        ChannelLifecycle sessions,
        FragmentReceiver fragments,
        FrameLimits limits,
        FrameDispatcher dispatcher,
        Action recordMalformedSlice
    )
    {
        this.sessions = sessions;
        this.fragments = fragments;
        this.limits = limits;
        this.dispatcher = dispatcher;
        this.recordMalformedSlice = recordMalformedSlice;
    }

    public void ReadFrames(
        FrameReader reader,
        uint connection,
        byte core,
        FragmentMark? mark = null,
        PooledBuffer? lease = null
    )
    {
        var generation = sessions.Generation;
        reader.BatchCore = core;
        try
        {
            while (
                sessions.CloseReason == null
                && (connection == 0 || sessions.Generation == generation)
            )
            {
                var active = sessions.GetSession();
                reader.CoreMinor = active?.Core.Minor ?? BinaryWriter.NewestMinor;
                reader.ProtocolMinor = active?.Protocol.Minor ?? BinaryWriter.NewestMinor;
                Frame? frame;
                try
                {
                    frame = reader.ReadNext();
                }
                catch (Exception error)
                    when (error is DecodeException || error is ArgumentException)
                {
                    recordMalformedSlice();
                    return;
                }
                if (frame == null)
                {
                    return;
                }
                if (frame.Kind == FrameKind.Fragment)
                {
                    fragments.Receive(this, sessions, connection, core, frame.Body!, frame.Ends);
                }
                else if (!limits.Allows(frame.Kind, reader.LastFrameLength))
                {
                    if (core == SupportedCore.Version.Major)
                    {
                        limits.Refuse(sessions, connection, frame.Kind, frame.Id);
                    }
                }
                else if (core == SupportedCore.Version.Major || FrameLayout.IsStable(frame.Kind))
                {
                    dispatcher.Dispatch(connection, frame, mark, lease);
                }
                reader.SkipFrame();
            }
        }
        catch (Exception error) when (error is DecodeException || error is ChannelException) { }
    }
}

#nullable enable
using System;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Internal.Network;

internal readonly struct DispatchEntry
{
    public DispatchEntry(
        Action? task,
        Frame? frame = null,
        IDispatchWork? work = null,
        EndpointDispatch? owner = null,
        bool hasExclusiveBody = false,
        PooledBuffer? lease = null
    )
    {
        Task = task;
        Frame = frame;
        Work = work;
        Owner = owner;
        HasExclusiveBody = hasExclusiveBody;
        Lease = lease;
        Lease?.Retain();
        var body = frame?.Body;
        Body =
            body == null
                ? default
                : new ArraySegment<byte>(body.Buffer, body.Offset, body.UnreadLength);
        Minor = body?.Minor ?? 0;
    }

    private Action? Task { get; }

    private IDispatchWork? Work { get; }

    public EndpointDispatch? Owner { get; }
    public bool IsRevoked => Owner?.IsRevoked == true;

    /// <summary>The task reads its body from here, which can move to a smaller buffer in the meantime.</summary>
    public Frame? Frame { get; }

    public PooledBuffer? Lease { get; }

    // Accounting must survive a caller replacing or advancing the public frame's reader.
    public ArraySegment<byte> Body { get; }
    private ushort Minor { get; }
    public bool HasExclusiveBody { get; }

    public int BufferLength => Body.Array?.Length ?? Lease?.Length ?? 0;

    public DispatchEntry MoveBody(byte[] buffer, int start, int end, bool isPrivate)
    {
        Frame!.Body = new BinaryReader(buffer, start, end) { Minor = Minor };
        Lease?.Release();
        return new DispatchEntry(Task, Frame, Work, Owner, isPrivate);
    }

    public void ReleaseLease() => Lease?.Release();

    public ICapacityWork? CapacityWork => IsRevoked ? null : Work as ICapacityWork;

    public void Dispatch()
    {
        if (IsRevoked)
            return;
        if (Work != null)
            Work.Dispatch();
        else
            Task!();
    }
}

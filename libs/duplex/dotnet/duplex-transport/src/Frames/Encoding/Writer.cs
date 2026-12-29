#nullable enable
using System;
using Typeport.Duplex.Internal.Frames;
using Typeport.Typedef.Core.Validation;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Integration;

public class FrameEncoder
{
    private protected readonly BinaryWriter writer;
    private long limit = long.MaxValue;

    public FrameEncoder(BinaryWriter writer)
    {
        this.writer = writer;
    }

    public int? LastFrameStart { get; internal set; }

    internal byte[] Buffer => writer.Buffer;

    internal void CopyTo(FrameEncoder destination)
    {
        if (LastFrameStart != 0 || writer.Size == 0)
            throw new InvalidOperationException("A transaction requires one complete frame.");
        destination.LastFrameStart = destination.writer.Size;
        destination.writer.WriteRaw(writer.Buffer, 0, writer.Size);
    }

    public ushort Minor
    {
        set => writer.Minor = value;
    }

    public void Validate(bool validates, long bodyLimit)
    {
        writer.Validate(validates);
        limit = bodyLimit;
    }

    public void WriteMessage(uint typeId, uint? id, Action<BinaryWriter> write) =>
        WriteMessage(typeId, id, write, static (encode, writer) => encode(writer));

    public void WriteMessage<T>(uint typeId, uint? id, T message, Action<T, BinaryWriter> write)
    {
        var start = StartFrame(FrameKind.Message);
        try
        {
            writer.WriteU32(FrameLayout.GetMessageKey(typeId, id.HasValue));
            if (id.HasValue)
            {
                writer.WriteU32(id.Value);
            }
            var bodyStart = writer.Size;
            write(message, writer);
            EnforceLimit(bodyStart);
        }
        catch (Exception error)
        {
            writer.Truncate(start);
            var exception = ChannelException.ConvertError(error);
            if (exception == error)
            {
                throw;
            }
            throw exception;
        }
        FinishFrame(start);
    }

    public void WriteEncodedMessage(uint typeId, uint? id, byte[] body)
    {
        var start = StartFrame(FrameKind.Message);
        writer.WriteU32(FrameLayout.GetMessageKey(typeId, id.HasValue));
        if (id.HasValue)
        {
            writer.WriteU32(id.Value);
        }
        writer.WriteRaw(body);
        FinishFrame(start);
    }

    public void WritePrepared(byte[] frame)
    {
        LastFrameStart = writer.Size;
        writer.WriteRaw(frame);
    }

    public void WriteCredit(FrameKind kind, uint id, uint count)
    {
        var start = StartFrame(kind);
        writer.WriteU32(id);
        writer.WriteU32(count);
        FinishFrame(start);
    }

    public void WriteCancel(uint id)
    {
        var start = StartFrame(FrameKind.Cancel);
        writer.WriteU32(id);
        FinishFrame(start);
    }

    public void WriteSegment(FrameKind kind, uint id, Action<BinaryWriter> write) =>
        WriteSegment(kind, id, write, static (encode, writer) => encode(writer));

    public void WriteSegment<T>(FrameKind kind, uint id, T value, Action<T, BinaryWriter> write)
    {
        var frameStart = StartFrame(kind);
        try
        {
            writer.WriteU32(id);
            if (kind == FrameKind.Failure)
                writer.WriteU32(FrameLayout.DeclaredFailure);
            var body = writer.Size;
            write(value, writer);
            EnforceLimit(body);
            FinishFrame(frameStart);
        }
        catch
        {
            writer.Truncate(frameStart);
            throw;
        }
    }

    public int WritePackedItems<TState>(
        FrameKind kind,
        uint id,
        int maxCount,
        long maxFrame,
        TState state,
        Func<TState, BinaryWriter, bool> writeNext,
        Action<TState> acceptItem,
        out Exception? deferredError
    )
    {
        var count = StreamPack.WriteBulk(
            writer,
            limit,
            maxFrame,
            (byte)kind,
            id,
            maxCount,
            state,
            writeNext,
            acceptItem,
            out deferredError,
            out var frameStart
        );
        if (frameStart.HasValue)
            LastFrameStart = frameStart.Value;
        return count;
    }

    public void WriteRejection(uint id, ErrorCode code, Violation? violation)
    {
        // A custom codec can reject a request without the violation required by Invalid.
        if (
            code == ErrorCode.Invalid
            && (
                violation?.Path == null
                || !Enum.IsDefined(typeof(Requirement), violation.Requirement)
            )
        )
            code = ErrorCode.HandlerFailure;
        var start = StartFrame(FrameKind.Failure);
        writer.WriteU32(id);
        writer.WriteU32((uint)code);
        if (code == ErrorCode.Invalid)
        {
            ViolationCodec.Write(writer, violation!);
        }
        FinishFrame(start);
    }

    public void WriteControl(Control control)
    {
        var start = StartFrame(control.Kind);
        try
        {
            WriteControlBody(control);
        }
        catch
        {
            writer.Truncate(start);
            throw;
        }
        FinishFrame(start);
    }

    private void WriteControlBody(Control control)
    {
        switch (control.Kind)
        {
            case FrameKind.Open:
                OpenCodec.Write(
                    writer,
                    new Open(
                        control.Id,
                        control.Core.ToVersion(),
                        control.Protocol.ToVersion(),
                        control.Fingerprint
                    )
                );
                writer.WriteRaw(control.Payload);
                break;
            case FrameKind.Ack:
                AckCodec.Write(
                    writer,
                    new Ack(
                        control.Id,
                        control.Connection,
                        control.Core.ToVersion(),
                        control.Protocol.ToVersion(),
                        control.Fingerprint,
                        control.Deprecation
                    )
                );
                writer.WriteRaw(control.Payload);
                break;
            case FrameKind.Refuse:
                RefuseCodec.Write(
                    writer,
                    new Refuse(
                        control.Id,
                        (uint)control.Reason,
                        control.Core.ToVersion(),
                        control.Protocol.ToVersion(),
                        control.Majors
                    )
                );
                writer.WriteRaw(control.Payload);
                break;
            case FrameKind.Close:
                CloseCodec.Write(writer, new Close(control.Reason));
                break;
        }
    }

    private protected void EnforceLimit(int bodyStart)
    {
        if (writer.Size - bodyStart > limit)
        {
            throw ChannelException.CreateInvalid(new Violation(new uint[0], Requirement.Limit));
        }
    }

    private int StartFrame(FrameKind kind)
    {
        var start = writer.Size;
        writer.WriteByte((byte)kind);
        writer.WriteByte(0);
        return start;
    }

    private void FinishFrame(int start)
    {
        writer.FinishLength(start + 1);
        LastFrameStart = start;
    }
}

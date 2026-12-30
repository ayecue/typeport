#nullable enable
using System;
using Typeport.Duplex.Internal.Frames;
using Typeport.Typecast.Binary.Errors;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Integration;

public ref struct FrameReader
{
    private const byte Core1 = 1;

    private readonly BinaryReader reader;
    private readonly int end;

    public FrameReader(byte[] batch, int start, int end)
    {
        reader = new BinaryReader(batch, start, end);
        this.end = end;
        CoreMinor = BinaryWriter.NewestMinor;
        ProtocolMinor = BinaryWriter.NewestMinor;
        BatchCore = BatchWriter.CoreMajor;
        LastFrameLength = 0;
    }

    public ushort CoreMinor { get; set; }

    public ushort ProtocolMinor { get; set; }

    /// <summary>From the batch header. Selects the layout of <c>Open</c> and is part of the <c>Listen</c> control.</summary>
    public byte BatchCore { get; set; }

    public int LastFrameLength { get; private set; }

    public Frame? ReadNext()
    {
        for (; ; )
        {
            reader.End = end;
            if (reader.UnreadLength == 0)
            {
                return null;
            }
            var start = reader.Offset;
            var head = reader.ReadByte();
            var declaredEnd = FrameLayout.ReadEnd(reader, head);
            if (declaredEnd > end)
            {
                throw new DecodeException("a frame past the end of its slice");
            }
            var frameEnd = (int)declaredEnd;
            LastFrameLength = frameEnd - start;
            var kind = (uint)(head & FrameLayout.KindMask);
            reader.End = frameEnd;
            var frame = FrameLayout.HasKnownKind(kind) ? Read((FrameKind)kind, frameEnd) : null;
            if (frame != null)
            {
                return frame;
            }
            reader.Offset = frameEnd;
        }
    }

    public void SkipFrame() => reader.Offset = reader.End;

    private Frame? Read(FrameKind kind, int frameEnd)
    {
        reader.Minor = FrameLayout.IsControl(kind) ? CoreMinor : ProtocolMinor;
        switch (kind)
        {
            case FrameKind.Message:
            {
                var key = reader.ReadU32();
                uint? id = key % 2 == 1 ? reader.ReadU32() : null;
                return new Frame(kind)
                {
                    TypeId = key / 2,
                    Id = id,
                    Body = ReadBody(frameEnd),
                };
            }
            case FrameKind.ResponseEnd:
            case FrameKind.ResponseStart:
            case FrameKind.ResponseItem:
            case FrameKind.MessageItem:
            case FrameKind.MessageEnd:
                return new Frame(kind) { Id = reader.ReadU32(), Body = ReadBody(frameEnd) };
            case FrameKind.ResponseItems:
            case FrameKind.MessageItems:
            {
                var id = reader.ReadU32();
                var low = reader.ReadByte();
                var high = reader.ReadByte();
                var count = (ushort)(low | (high << 8));
                if (count == 0)
                    throw new DecodeException("a packed item frame of no items");
                var bodyStart = reader.Offset;
                for (var i = 0; i < count; i++)
                {
                    var itemLength = reader.ReadLength();
                    if (itemLength > frameEnd - reader.Offset)
                        throw new DecodeException("a truncated packed item");
                    reader.Offset += itemLength;
                }
                if (reader.Offset != frameEnd)
                    throw new DecodeException("trailing bytes in a packed item frame");
                return new Frame(kind)
                {
                    Id = id,
                    Count = count,
                    Body = new BinaryReader(reader.Buffer, bodyStart, frameEnd)
                    {
                        Minor = reader.Minor,
                    },
                };
            }
            case FrameKind.Failure:
            {
                var id = reader.ReadU32();
                var code = reader.ReadU32();
                if (code == FrameLayout.DeclaredFailure)
                    return new Frame(kind) { Id = id, Body = ReadBody(frameEnd) };
                if (!Enum.IsDefined(typeof(ErrorCode), code))
                    throw new DecodeException($"no error code {code}");
                var error = (ErrorCode)code;
                var violation = error == ErrorCode.Invalid ? ViolationCodec.Read(reader) : null;
                return new Frame(kind)
                {
                    Id = id,
                    Code = error,
                    IsPeerRejection = true,
                    Violation = violation,
                    Body = ReadBody(frameEnd),
                };
            }
            case FrameKind.ResponseCredit:
            case FrameKind.MessageCredit:
            {
                var id = reader.ReadU32();
                return new Frame(kind) { Id = id, Count = reader.ReadU32() };
            }
            case FrameKind.Cancel:
                return new Frame(kind) { Id = reader.ReadU32() };
            case FrameKind.Fragment:
            {
                var ends = reader.ReadBool();
                return new Frame(kind) { Ends = ends, Body = ReadBody(frameEnd) };
            }
            case FrameKind.Listen:
                return new Frame(kind)
                {
                    Control = new Control(kind) { Core = new VersionNumber(BatchCore, 0) },
                };
            case FrameKind.Ping:
            case FrameKind.Pong:
                return new Frame(kind) { Control = new Control(kind) };
            case FrameKind.Open:
            {
                var open = BatchCore == Core1 ? ReadCore1Open(reader) : OpenCodec.Read(reader);
                return new Frame(kind)
                {
                    Control = new Control(kind)
                    {
                        Id = open.Id,
                        Core = VersionNumber.CreateFromVersion(open.Core),
                        Protocol = VersionNumber.CreateFromVersion(open.Protocol),
                        Fingerprint = open.Fingerprint,
                        Payload = reader.TakeAll(),
                    },
                };
            }
            case FrameKind.Ack:
            {
                var ack = AckCodec.Read(reader);
                if (ack.Connection == 0)
                {
                    throw new DecodeException("an ack of connection 0");
                }
                return new Frame(kind)
                {
                    Control = new Control(kind)
                    {
                        Id = ack.Id,
                        Connection = ack.Connection,
                        Core = VersionNumber.CreateFromVersion(ack.Core),
                        Protocol = VersionNumber.CreateFromVersion(ack.Protocol),
                        Fingerprint = ack.Fingerprint,
                        Deprecation = ack.Deprecation,
                        Payload = reader.TakeAll(),
                    },
                };
            }
            case FrameKind.Refuse:
            {
                var refuse = RefuseCodec.Read(reader);
                var reason = Enum.IsDefined(typeof(ErrorCode), refuse.Reason)
                    ? (ErrorCode)refuse.Reason
                    : ErrorCode.VersionMismatch;
                return new Frame(kind)
                {
                    Control = new Control(kind)
                    {
                        Id = refuse.Id,
                        Reason = reason,
                        Core = VersionNumber.CreateFromVersion(refuse.Core),
                        Protocol = VersionNumber.CreateFromVersion(refuse.Protocol),
                        Majors = refuse.Majors,
                        Payload = reader.TakeAll(),
                    },
                };
            }
            case FrameKind.Close:
                return new Frame(kind)
                {
                    Control = new Control(kind) { Reason = CloseCodec.Read(reader).Reason },
                };
            default:
                return null;
        }
    }

    // Core 1 encodes the fingerprint after the versions.
    private static Open ReadCore1Open(BinaryReader reader)
    {
        var id = reader.ReadFixed32();
        var core = VersionCodec.Read(reader);
        var protocol = VersionCodec.Read(reader);
        return new Open(id, core, protocol, reader.ReadFixed32());
    }

    private BinaryReader ReadBody(int frameEnd) =>
        new BinaryReader(reader.Buffer, reader.Offset, frameEnd) { Minor = reader.Minor };

    public static FrameHead? ReadHead(BinaryReader content)
    {
        var reader = content.GetRemainder();
        try
        {
            var head = reader.ReadByte();
            var kind = (uint)(head & FrameLayout.KindMask);
            var length = FrameLayout.ReadEnd(reader, head) - content.Offset;
            if (!FrameLayout.HasKnownKind(kind))
            {
                return null;
            }
            var frameKind = (FrameKind)kind;
            return new FrameHead(frameKind, length, ReadId(frameKind, reader));
        }
        catch (DecodeException)
        {
            return null;
        }
    }

    private static uint? ReadId(FrameKind kind, BinaryReader reader)
    {
        try
        {
            if (kind != FrameKind.Message)
            {
                return FrameLayout.IsControl(kind) || kind == FrameKind.Fragment
                    ? null
                    : reader.ReadU32();
            }
            var key = reader.ReadU32();
            return key % 2 == 1 ? reader.ReadU32() : null;
        }
        catch (DecodeException)
        {
            return null;
        }
    }
}

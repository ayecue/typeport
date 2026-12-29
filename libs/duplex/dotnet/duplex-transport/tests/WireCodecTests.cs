using Typeport.Typecast.Binary.Errors;
using static Typeport.Duplex.Tests.CodecVerifier;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests;

public class WireCodecTests
{
    [Fact]
    public void should_preserve_header_and_control_bytes()
    {
        var core = new Version(1, 128);
        var protocol = new Version(258, 65535);
        const uint Id = 0x12345678;
        const uint Fingerprint = 0x89abcdef;
        const uint Connection = 0x10203040;

        AssertEncoding(
            "018002",
            new BatchHeader(1, 128),
            BatchHeaderCodec.Write,
            BatchHeaderCodec.Read
        );
        AssertEncoding(
            "0178563412efcdab89",
            new Route(Role.Provider, Id, Fingerprint),
            RouteCodec.Write,
            RouteCodec.Read
        );
        AssertEncoding("11", FrameKind.Fragment, FrameKindCodec.Write, FrameKindCodec.Read);
        AssertEncoding(
            "78563412efcdab890180028204dfff07",
            new Open(Id, core, protocol, Fingerprint),
            OpenCodec.Write,
            OpenCodec.Read
        );
        AssertEncoding(
            "007856341240302010efcdab890180028204dfff07",
            new Ack(Id, Connection, core, protocol, Fingerprint, null),
            AckCodec.Write,
            AckCodec.Read
        );
        AssertEncoding(
            "017856341240302010efcdab890180028204dfff0702c3a9",
            new Ack(Id, Connection, core, protocol, Fingerprint, "é"),
            AckCodec.Write,
            AckCodec.Read
        );
        AssertEncoding("0e", new Close(ErrorCode.Overload), CloseCodec.Write, CloseCodec.Read);
    }

    [Fact]
    public void should_preserve_unknown_refusal_codes_and_reject_unknown_enum_members()
    {
        var refusal = AssertEncoding(
            "7856341280100180028204dfff0703018002dfff07",
            new Refuse(
                0x12345678,
                1024,
                new Version(1, 128),
                new Version(258, 65535),
                [1, 128, 65535]
            ),
            RefuseCodec.Write,
            RefuseCodec.Read
        );

        Assert.Equal(1024u, refusal.Reason);
        Assert.Throws<DecodeException>(() => CloseCodec.Read(new BinaryReader([16])));
        Assert.Throws<DecodeException>(() => RoleCodec.Read(new BinaryReader([2])));
    }

    [Fact]
    public void should_bound_a_violation_to_its_frame()
    {
        const string Hex = "050400018002f7ffffff1f";
        AssertEncoding(
            Hex,
            new Violation([0, 1, 128, uint.MaxValue], Requirement.Limit),
            ViolationCodec.Write,
            ViolationCodec.Read
        );
        var bytes = Convert.FromHexString(Hex);
        var reader = new BinaryReader(bytes, 0, bytes.Length - 1);

        Assert.Throws<DecodeException>(() => ViolationCodec.Read(reader));
        Assert.Throws<DecodeException>(() => ViolationCodec.Read(new BinaryReader([99, 0])));
    }
}

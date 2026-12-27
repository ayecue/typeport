namespace Typeport.Duplex.Tests;

public sealed class ProtocolValuesTests
{
    // Numeric codes are fixed by the core 1.0 protocol definition.
    [Theory]
    [InlineData(Role.Client, 0u)]
    [InlineData(Role.Provider, 1u)]
    public void should_assign_protocol_values_to_roles(Role role, uint value)
    {
        Assert.Equal(typeof(uint), Enum.GetUnderlyingType(typeof(Role)));
        Assert.Equal(value, (uint)role);
    }

    [Theory]
    [InlineData(FrameKind.Message, 0u)]
    [InlineData(FrameKind.ResponseEnd, 1u)]
    [InlineData(FrameKind.Failure, 2u)]
    [InlineData(FrameKind.Cancel, 3u)]
    [InlineData(FrameKind.Listen, 4u)]
    [InlineData(FrameKind.Open, 5u)]
    [InlineData(FrameKind.Ack, 6u)]
    [InlineData(FrameKind.Refuse, 7u)]
    [InlineData(FrameKind.Ping, 8u)]
    [InlineData(FrameKind.Pong, 9u)]
    [InlineData(FrameKind.Close, 10u)]
    [InlineData(FrameKind.ResponseStart, 11u)]
    [InlineData(FrameKind.ResponseItem, 12u)]
    [InlineData(FrameKind.ResponseCredit, 13u)]
    [InlineData(FrameKind.MessageItem, 14u)]
    [InlineData(FrameKind.MessageEnd, 15u)]
    [InlineData(FrameKind.MessageCredit, 16u)]
    [InlineData(FrameKind.Fragment, 17u)]
    public void should_assign_protocol_values_to_frame_kinds(FrameKind kind, uint value)
    {
        Assert.Equal(typeof(uint), Enum.GetUnderlyingType(typeof(FrameKind)));
        Assert.Equal(value, (uint)kind);
    }

    [Theory]
    [InlineData(ErrorCode.ClosedChannel, 1u)]
    [InlineData(ErrorCode.Timeout, 2u)]
    [InlineData(ErrorCode.VersionMismatch, 3u)]
    [InlineData(ErrorCode.Busy, 4u)]
    [InlineData(ErrorCode.ConnectionLoss, 5u)]
    [InlineData(ErrorCode.Panic, 6u)]
    [InlineData(ErrorCode.UnhandledMessage, 7u)]
    [InlineData(ErrorCode.DroppedMessage, 8u)]
    [InlineData(ErrorCode.HandlerFailure, 9u)]
    [InlineData(ErrorCode.MalformedMessage, 10u)]
    [InlineData(ErrorCode.UnsupportedVersion, 11u)]
    [InlineData(ErrorCode.Denial, 12u)]
    [InlineData(ErrorCode.Cancellation, 13u)]
    [InlineData(ErrorCode.Insecure, 14u)]
    [InlineData(ErrorCode.Overload, 15u)]
    [InlineData(ErrorCode.Invalid, 16u)]
    public void should_assign_protocol_values_to_error_codes(ErrorCode code, uint value)
    {
        Assert.Equal(typeof(uint), Enum.GetUnderlyingType(typeof(ErrorCode)));
        Assert.Equal(value, (uint)code);
    }

    [Fact]
    public void should_assign_values_to_security_levels()
    {
        Assert.Equal(0, (int)SecurityLevel.Encryption);
        Assert.Equal(1, (int)SecurityLevel.Authentication);
    }

    [Fact]
    public void should_mark_capabilities_as_flags()
    {
        Assert.True(Attribute.IsDefined(typeof(Capabilities), typeof(FlagsAttribute)));
        Assert.Equal(0, (int)Capabilities.None);
        Assert.Equal(1, (int)Capabilities.Persistent);
        Assert.True((Capabilities.None | Capabilities.Persistent).HasFlag(Capabilities.Persistent));
    }
}

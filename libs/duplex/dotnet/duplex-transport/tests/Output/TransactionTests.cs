using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Tests.Output;

public class TransactionTests : RouteSetup
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_a_frame_opened_during_the_capacity_check(bool fromDriver)
    {
        var route = AttachRoute(1);
        FrameEncoder? open = null;
        ReenterCheck(fromDriver, () => open = BeginFrame(2));

        Assert.False(TryWrite(route, 0xA1));

        Assert.NotNull(open);
        Assert.Equal(1, transport.Writer.FrameNumber);
        open.WriteEncodedMessage(0, null, [0xA2]);
        transport.Writer.CommitFrame(1);
        Assert.True(TryWrite(route, 0xA3));
        Assert.Equal(new byte[] { 0xA2, 0xA3 }, FlushValues());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_report_no_capacity_while_a_reentrant_frame_is_open(bool fromDriver)
    {
        var route = AttachRoute(1);
        ReenterCheck(fromDriver, () => BeginFrame(2));

        Assert.False(route.HasCapacity());

        transport.Writer.CancelFrame(1);
        Assert.True(route.HasCapacity());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_not_begin_a_frame_if_the_check_ends_the_transport(bool fromDriver)
    {
        var route = AttachRoute(1);
        ReenterCheck(fromDriver, transport.Disconnect);

        Assert.False(TryWrite(route, 0xA1));

        Assert.Equal(ErrorCode.ConnectionLoss, transport.EndReason);
        Assert.Equal(0, transport.Writer.FrameNumber);
        Assert.Equal(0, transport.Writer.OrderedBytes);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_the_frame_of_a_replacement_route(bool fromDriver)
    {
        var revoked = AttachRoute(1);
        EndpointRoute? replacement = null;
        FrameEncoder? open = null;
        ReenterCheck(
            fromDriver,
            () =>
            {
                revoked.Detach();
                replacement = AttachRoute(1);
                open = BeginFrame(1);
            }
        );

        Assert.False(TryWrite(revoked, 0xA1));

        open!.WriteEncodedMessage(0, null, [0xA2]);
        transport.Writer.CommitFrame(1);
        Assert.False(TryWrite(revoked, 0xA1));
        Assert.True(TryWrite(replacement!, 0xA3));
        Assert.Equal(new byte[] { 0xA2, 0xA3 }, FlushValues());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_write_after_a_frame_committed_during_the_check(bool fromDriver)
    {
        var first = AttachRoute(1);
        var second = AttachRoute(2);
        ReenterCheck(fromDriver, () => Assert.True(TryWrite(second, 0xA2)));

        Assert.True(TryWrite(first, 0xA1));

        Assert.Equal(new byte[] { 0xA2, 0xA1 }, FlushValues());
    }

    [Fact]
    public void should_refuse_to_commit_after_the_route_is_revoked()
    {
        var route = AttachRoute(1);
        Assert.True(TryBegin(route, out var frame));
        frame.Encoder.WriteEncodedMessage(0, null, [0xA1]);
        route.Detach();

        ChannelException? failure = null;
        try
        {
            frame.Commit();
        }
        catch (ChannelException error)
        {
            failure = error;
        }

        Assert.Equal(ChannelExceptionKind.Unavailable, failure?.Kind);
        Assert.Equal(0, transport.Writer.OrderedBytes);
        Assert.True(TryWrite(AttachRoute(1), 0xA2));
        Assert.Equal(new byte[] { 0xA2 }, FlushValues());
    }
}

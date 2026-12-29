using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Tracking.Client;

namespace Typeport.Duplex.Client.Strategy.Snapshot.Tests;

public class BindingTests : BindingSetup
{
    [Fact]
    public void should_require_a_connection_and_a_keyed_message_of_the_client()
    {
        var observer = pair.CreateObserver(pair.Transports.Local);
        Assert.Throws<ChannelException>(() =>
            ClientSnapshotBinder.Bind<Position>(observer, Position.MessageType, Options)
        );
        pair.CreateTracker(pair.Transports.Remote);
        pair.Transports.Run();
        Assert.Throws<ArgumentException>(() =>
            ClientSnapshotBinder.Bind<Status>(observer, Status.MessageType, Options)
        );
        Assert.Throws<ChannelException>(() =>
            ClientSnapshotBinder.Bind<Position>(observer, Event.MessageType, Options)
        );
        var binding = ClientSnapshotBinder.Bind<Position>(observer, Position.MessageType, Options);
        Assert.Equal(DeliveryStatus.Stored, binding.Submit(new Position(1, "value")));
        Assert.Throws<ChannelException>(() =>
            ClientSnapshotBinder.Bind<Position>(observer, Position.MessageType, Options)
        );
    }

    [Fact]
    public void should_send_the_last_value_of_each_key_after_a_flush()
    {
        var binding = ClientSnapshotBinder.Bind<Position>(Connect(), Position.MessageType, Options);
        binding.Submit(new Position(1, "first"));
        binding.Submit(new Position(2, "other"));
        binding.Submit(new Position(3, "invalid"));
        Assert.Equal(DeliveryStatus.Replaced, binding.Submit(new Position(1, "last")));
        Assert.True(binding.Invalidate(3));
        Assert.False(binding.Invalidate(3));
        pair.Transports.Run();
        Assert.Empty(pair.Trace);
        binding.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:1:last", "position:2:other"], pair.Trace);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_follow_the_validation_option_of_the_channel(bool skipValidation)
    {
        var binding = ClientSnapshotBinder.Bind<Position>(
            Connect(skipValidation),
            Position.MessageType,
            Options
        );
        binding.Submit(new Position(1, "valid"));
        var empty = new Position(1, "");
        if (skipValidation)
        {
            var error = Assert.Throws<Typeport.Typecast.Binary.Errors.EncodeException>(() =>
                binding.Submit(empty)
            );
            Assert.Equal(Typeport.Typecast.Binary.Errors.EncodeFailure.OutOfRange, error.Failure);
            return;
        }
        var stats = strategy.GetStats();
        Assert.Equal(
            ErrorCode.Invalid,
            Assert.Throws<ChannelException>(() => binding.Submit(empty)).Code
        );
        Assert.Equivalent(stats, strategy.GetStats(), strict: true);
        binding.Flush();
        pair.Transports.Run();
        Assert.Equal(["position:1:valid"], pair.Trace);
    }

    [Fact]
    public void should_keep_the_pending_value_and_forget_a_refused_one()
    {
        var binding = ClientSnapshotBinder.Bind<Position>(Connect(), Position.MessageType, Options);
        binding.Submit(new Position(1, "first"));
        pair.Transports.Block();
        Assert.Equal(DeliveryStatus.Replaced, binding.Submit(new Position(1, "small")));
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => binding.Submit(new Position(1, "larger"))).Code
        );
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => binding.Submit(new Position(2, "new"))).Code
        );
        binding.Flush();
        pair.Transports.Run();
        Assert.Empty(pair.Trace);
        pair.Transports.Unblock();
        pair.Transports.Advance(10);
        Assert.Equal(["position:1:small"], pair.Trace);
        Assert.Equal(1, strategy.GetStats().Committed);
    }
}

using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Provider.Strategy.Snapshot.Tests;

public class BindingTests : BindingSetup
{
    [Fact]
    public void should_require_a_connection_and_a_keyed_message_of_the_provider()
    {
        var tracker = pair.CreateTracker(pair.Transports.Local);
        Assert.Throws<ChannelException>(() =>
            ProviderSnapshotBinder.Bind<Status>(tracker, Status.MessageType, Options)
        );
        pair.CreateObserver(pair.Transports.Remote);
        pair.Transports.Run();
        Assert.Throws<ArgumentException>(() =>
            ProviderSnapshotBinder.Bind<Position>(tracker, Position.MessageType, Options)
        );
        Assert.Throws<ChannelException>(() =>
            ProviderSnapshotBinder.Bind<Status>(tracker, Notice.MessageType, Options)
        );
        var binding = ProviderSnapshotBinder.Bind<Status>(tracker, Status.MessageType, Options);
        Assert.Equal(DeliveryStatus.Stored, binding.Submit(new Status("value", 1)));
        Assert.Throws<ChannelException>(() =>
            ProviderSnapshotBinder.Bind<Status>(tracker, Status.MessageType, Options)
        );
    }

    [Fact]
    public void should_send_the_last_value_of_each_key_after_a_flush()
    {
        var binding = ProviderSnapshotBinder.Bind<Status>(Connect(), Status.MessageType, Options);
        binding.Submit(new Status("first", 1));
        binding.Submit(new Status("other", 2));
        binding.Submit(new Status("invalid", 3));
        Assert.Equal(DeliveryStatus.Replaced, binding.Submit(new Status("last", 1)));
        Assert.True(binding.Invalidate(3));
        Assert.False(binding.Invalidate(3));
        pair.Transports.Run();
        Assert.Empty(pair.Trace);
        binding.Flush();
        pair.Transports.Run();
        Assert.Equal(["status:1:last", "status:2:other"], pair.Trace);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_follow_the_validation_option_of_the_channel(bool skipValidation)
    {
        var binding = ProviderSnapshotBinder.Bind<Status>(
            Connect(skipValidation),
            Status.MessageType,
            Options
        );
        binding.Submit(new Status("valid", 1));
        var empty = new Status("", 1);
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
        Assert.Equal(["status:1:valid"], pair.Trace);
    }

    [Fact]
    public void should_keep_the_pending_value_and_forget_a_refused_one()
    {
        var binding = ProviderSnapshotBinder.Bind<Status>(Connect(), Status.MessageType, Options);
        binding.Submit(new Status("first", 1));
        pair.Transports.Block();
        Assert.Equal(DeliveryStatus.Replaced, binding.Submit(new Status("small", 1)));
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => binding.Submit(new Status("larger", 1))).Code
        );
        Assert.Equal(
            ErrorCode.Overload,
            Assert.Throws<ChannelException>(() => binding.Submit(new Status("new", 2))).Code
        );
        binding.Flush();
        pair.Transports.Run();
        Assert.Empty(pair.Trace);
        pair.Transports.Unblock();
        pair.Transports.Advance(10);
        Assert.Equal(["status:1:small"], pair.Trace);
        Assert.Equal(1, strategy.GetStats().Committed);
    }
}

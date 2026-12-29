using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests.Output;

public class DeliverySubmissionTests : DeliverySubmissionSetup
{
    [Fact]
    public void should_require_a_callback_for_every_storage_request()
    {
        var store = Assert.Single(
            typeof(IDeliverySubmission).GetMethods(),
            m => m.Name == nameof(IDeliverySubmission.Store)
        );
        Assert.Equal(typeof(void), store.ReturnType);
        var parameters = store.GetParameters();
        Assert.Equal(2, parameters.Length);
        Assert.Equal(typeof(Action<object>), parameters[0].ParameterType);
        Assert.False(parameters[0].IsOptional);
        Assert.Equal(typeof(object), parameters[1].ParameterType);
        Assert.True(parameters[1].IsOptional);
        Assert.Null(parameters[1].DefaultValue);
    }

    [Fact]
    public void should_commit_once_after_the_strategy_returns()
    {
        IDeliverySubmission? request = null;
        var events = new List<string>();
        strategy.OnSubmit = submission =>
        {
            request = submission;
            submission.Store(handle =>
            {
                strategy.Commit(handle);
                events.Add("commit");
            });
            events.Add("return");
        };

        Assert.Equal(DeliveryStatus.Stored, target.Submit(1, [0, 1, 0xA1]));
        var error = Assert.Throws<ChannelException>(() => request!.Store(_ => Assert.Fail()));
        Assert.Equal(ChannelExceptionKind.Unavailable, error.Kind);
        Assert.Equal(["return", "commit"], events);
        Assert.Equal(3, transport.Writer.StrategyBytes);
        hub.RunReadyWork();
        Assert.Equal(new byte[] { 0xA1 }, FlushValues());
    }

    [Fact]
    public void should_refuse_a_second_store_during_the_first_capacity_query()
    {
        var probes = 0;
        strategy.OnSubmit = submission =>
        {
            driver.OnCapacity = () =>
            {
                probes++;
                var error = Assert.Throws<ChannelException>(() =>
                    submission.Store(_ => Assert.Fail())
                );
                Assert.Equal(ChannelExceptionKind.Unavailable, error.Kind);
            };
            submission.Store(strategy.Commit);
        };

        Assert.Equal(DeliveryStatus.Stored, target.Submit(1, [0, 1, 0xA1]));
        Assert.Equal(1, probes);
        hub.RunReadyWork();
        Assert.Equal(new byte[] { 0xA1 }, FlushValues());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_the_previous_frame_if_the_strategy_throws(bool duringCommit)
    {
        target.Submit(1, [0, 1, 0xA1]);
        var previous = strategy.Pending;
        var failure = new ApplicationException();
        var calls = 0;
        strategy.OnSubmit = submission =>
        {
            submission.Store(
                _ =>
                {
                    calls++;
                    throw failure;
                },
                previous
            );
            if (!duringCommit)
                throw failure;
        };

        var error = Record.Exception(() => target.Submit(1, [0, 2, 0xA2, 0xA3]));
        Assert.Same(failure, error);
        Assert.Equal(duringCommit ? 1 : 0, calls);
        Assert.Equal(3, transport.Writer.StrategyBytes);
        hub.RunReadyWork();
        Assert.Equal(new byte[] { 0xA1 }, FlushValues());
        Assert.Equal(1, strategy.Accepted);
        Assert.Equal(0, transport.Writer.StrategyBytes);
    }
}

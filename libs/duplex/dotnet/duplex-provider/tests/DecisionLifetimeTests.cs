namespace Typeport.Duplex.Tests;

public class DecisionLifetimeTests : DecisionSetup
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_consume_one_value_task_and_reuse_one_encoded_reply(bool synchronous)
    {
        var source = new DecisionSource(acceptance);
        if (synchronous)
            source.Complete();
        var codec = new CallbackCodec();
        var router = new DecisionRouter { OnOpen = (_, _) => source.GetDecision() };
        var service = CreateService(router, codec);
        driver.QueuedBytes = 16 << 20;
        transport.Receive(EncodeOpen(7));
        if (!synchronous)
        {
            var worker = new Thread(source.Complete);
            worker.Start();
            worker.Join();
            Assert.Equal(0, codec.EncodedPayloads);
            hub.RunReadyWork();
        }
        Assert.Equal(1, source.Consumptions);
        Assert.Equal(1, codec.EncodedPayloads);
        Assert.Null(service.Connection);
        transport.Receive(EncodeOpen(7));
        driver.QueuedBytes = 0;
        driver.OnRandom = () => driver.QueuedBytes = 16 << 20;
        now += 10;
        Assert.Empty(TakeFrames());
        driver.QueuedBytes = 0;
        now += 10;
        Assert.Equal([DescribeAck(7)], TakeFrames());
        transport.Receive(EncodeOpen(7));
        Assert.Equal([DescribeAck(7)], TakeFrames());
        Assert.Equal(1, source.Consumptions);
        Assert.Equal(1, codec.EncodedPayloads);
        Assert.Equal(1, driver.IdentityCount);
    }

    [Fact]
    public void should_release_a_decision_after_a_rejected_completion_post()
    {
        var source = new DecisionSource(acceptance);
        CancellationToken token = default;
        var service = CreateService(
            new DecisionRouter
            {
                OnOpen = (_, cancellation) =>
                {
                    token = cancellation;
                    return source.GetDecision();
                },
            }
        );
        transport.Receive(EncodeOpen());
        hub.Stop();
        source.Complete();
        hub.RunReadyWork();
        Assert.True(token.IsCancellationRequested);
        Assert.Null(service.Connection);
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_discard_a_posted_completion_after_registration_reuse()
    {
        var source = new DecisionSource(acceptance);
        var old = CreateService(new DecisionRouter { OnOpen = (_, _) => source.GetDecision() });
        transport.Receive(EncodeOpen(5));
        source.Complete();
        old.Close();
        var replacement = CreateService(new DecisionRouter { OnOpen = (_, _) => new(acceptance) });
        Assert.Null(replacement.Connection);
        Assert.Equal(0, driver.IdentityCount);
        transport.Receive(EncodeOpen(5));
        Assert.Equal([DescribeAck(5)], TakeFrames());
        Assert.Equal(1, driver.IdentityCount);
    }
}

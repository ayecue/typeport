namespace Typeport.Duplex.Tests;

public class DecisionLifetimeTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_consume_one_value_task_and_reuse_one_encoded_reply(bool synchronous)
    {
        var fixture = new DecisionSetup();
        var source = new DecisionSource(DecisionSetup.acceptance);
        if (synchronous)
            source.Complete();
        var codec = new CallbackCodec();
        var router = new DecisionRouter { OnHandshake = (_, _) => source.GetDecision() };
        var service = fixture.CreateService(router, codec);
        fixture.driver.QueuedBytes = 16 << 20;
        fixture.transport.Receive(DecisionSetup.EncodeOpen(7));
        if (!synchronous)
        {
            var worker = new Thread(source.Complete);
            worker.Start();
            worker.Join();
            Assert.Equal(0, codec.EncodedPayloads);
            fixture.hub.RunReadyWork();
        }
        Assert.Equal(1, source.Consumptions);
        Assert.Equal(1, codec.EncodedPayloads);
        Assert.Null(service.Connection);
        fixture.transport.Receive(DecisionSetup.EncodeOpen(7));
        fixture.driver.QueuedBytes = 0;
        fixture.driver.OnRandom = () => fixture.driver.QueuedBytes = 16 << 20;
        fixture.now += 10;
        Assert.Empty(fixture.TakeFrames());
        fixture.driver.QueuedBytes = 0;
        fixture.now += 10;
        Assert.Equal([DecisionSetup.DescribeAck(7)], fixture.TakeFrames());
        fixture.transport.Receive(DecisionSetup.EncodeOpen(7));
        Assert.Equal([DecisionSetup.DescribeAck(7)], fixture.TakeFrames());
        Assert.Equal(1, source.Consumptions);
        Assert.Equal(1, codec.EncodedPayloads);
        Assert.Equal(1, fixture.driver.IdentityCount);
    }

    [Fact]
    public void should_release_a_decision_after_a_rejected_completion_post()
    {
        var fixture = new DecisionSetup();
        var source = new DecisionSource(DecisionSetup.acceptance);
        CancellationToken token = default;
        var service = fixture.CreateService(
            new DecisionRouter
            {
                OnHandshake = (_, cancellation) =>
                {
                    token = cancellation;
                    return source.GetDecision();
                },
            }
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen());
        fixture.hub.Stop();
        source.Complete();
        fixture.hub.RunReadyWork();
        Assert.True(token.IsCancellationRequested);
        Assert.Null(service.Connection);
        Assert.Empty(fixture.driver.SentBatches);
    }

    [Fact]
    public void should_discard_a_posted_completion_after_registration_reuse()
    {
        var fixture = new DecisionSetup();
        var source = new DecisionSource(DecisionSetup.acceptance);
        var old = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => source.GetDecision() }
        );
        fixture.transport.Receive(DecisionSetup.EncodeOpen(5));
        source.Complete();
        old.Close();
        var replacement = fixture.CreateService(
            new DecisionRouter { OnHandshake = (_, _) => new(DecisionSetup.acceptance) }
        );
        Assert.Null(replacement.Connection);
        Assert.Equal(0, fixture.driver.IdentityCount);
        fixture.transport.Receive(DecisionSetup.EncodeOpen(5));
        Assert.Equal([DecisionSetup.DescribeAck(5)], fixture.TakeFrames());
        Assert.Equal(1, fixture.driver.IdentityCount);
    }
}

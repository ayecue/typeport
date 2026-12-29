namespace Typeport.Duplex.TestSupport.Tests;

public sealed class QueuingDriverTests
{
    [Theory]
    [InlineData(false, 0)]
    [InlineData(true, 5)]
    public void should_count_bytes_only_while_the_peer_is_stalled(bool stalled, long expectedBytes)
    {
        using var driver = new QueuingDriver { HasStalledPeer = stalled };

        Assert.Equal(SubmissionKind.Untracked, driver.Submit([1, 2], 1).Kind);
        Assert.Equal(SubmissionKind.Untracked, driver.Submit([3, 4, 5], 2).Kind);
        Assert.Equal(expectedBytes, driver.QueuedBytes);
        Assert.Equal(2, driver.SentBatches.Count);
    }

    [Fact]
    public void should_run_the_send_callback_once_after_recording_the_batch()
    {
        using var driver = new QueuingDriver { HasStalledPeer = true };
        var calls = 0;
        driver.OnSend = () =>
        {
            calls++;
            Assert.Single(driver.SentBatches);
            Assert.Equal(2, driver.QueuedBytes);
            driver.Submit([3], 2);
        };

        driver.Submit([1, 2], 1);

        Assert.Equal(1, calls);
        Assert.Equal(3, driver.QueuedBytes);
        Assert.Equal(new byte[] { 1, 2 }, driver.SentBatches[0]);
        Assert.Equal(new byte[] { 3 }, driver.SentBatches[1]);
    }

    [Fact]
    public void should_consume_a_capacity_callback_even_when_it_throws()
    {
        using var driver = new QueuingDriver { QueuedBytes = 17 };
        var failure = new IOException();
        driver.OnCapacity = () => throw failure;

        Assert.Same(failure, Assert.Throws<IOException>(() => driver.QueuedBytes));
        Assert.Equal(17, driver.QueuedBytes);
    }
}

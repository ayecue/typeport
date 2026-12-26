using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using static Typeport.Duplex.IO.Stream.Tests.Support.Monitoring.FailureSetup;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Monitoring;

public class FailureTests
{
    [Fact]
    public void should_report_a_failed_read()
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new FailingStream(StreamOperation.Read));

        driver.Start();

        AssertEnd(hub, driver, FailureCategory.Read, submissionFailures: 0);
    }

    [Fact]
    public void should_report_a_failed_write_as_a_submission_failure()
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new FailingStream(StreamOperation.Write), [1]);

        driver.Start();

        AssertEnd(hub, driver, FailureCategory.Write, submissionFailures: 1);
    }

    [Fact]
    public void should_separate_a_failed_flush_from_a_write()
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new FailingStream(StreamOperation.Flush), [1]);

        driver.Start();

        AssertEnd(hub, driver, FailureCategory.Flush, submissionFailures: 0);
    }

    [Fact]
    public void should_report_an_invalid_length_as_framing()
    {
        var hub = new Hub();
        var driver = CreateDriver(
            hub,
            new SuppliedStream([0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])
        );

        driver.Start();

        AssertEnd(hub, driver, FailureCategory.Framing, submissionFailures: 0);
    }

    [Fact]
    public void should_report_a_truncated_record_as_framing()
    {
        var hub = new Hub();
        var stream = new SuppliedStream([4, 1]);
        var driver = CreateDriver(hub, stream);
        driver.Start();

        stream.End();

        AssertEnd(hub, driver, FailureCategory.Framing, submissionFailures: 0);
    }

    [Fact]
    public void should_not_report_the_end_of_the_stream_as_a_failure()
    {
        var hub = new Hub();
        var stream = new SuppliedStream([]);
        var driver = CreateDriver(hub, stream);
        driver.Start();

        stream.End();

        AssertEnd(hub, driver, null, submissionFailures: 0);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_not_report_a_local_close_as_a_failure(bool isAborted)
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new SuppliedStream([]));
        driver.Start();

        if (isAborted)
            driver.Abort();
        else
            driver.Dispose();

        AssertEnd(hub, driver, null, submissionFailures: 0);
    }

    [Fact]
    public void should_keep_the_first_cause_after_an_abort()
    {
        var hub = new Hub();
        var stream = new FailingStream(StreamOperation.Read);
        var driver = CreateDriver(hub, stream);
        driver.Start();
        // The stream closes after the failure is recorded, while its disconnect waits for the hub.
        Assert.True(SpinWait.SpinUntil(() => !stream.CanRead, WaitLimit));
        Assert.Null(driver.Transport.EndReason);

        driver.Abort();

        AssertEnd(hub, driver, FailureCategory.Read, submissionFailures: 0);
    }
}

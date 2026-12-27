using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Tests.Pressure;

public class WriteWakeupTests
{
    [Fact]
    public void should_request_one_notification_instead_of_polling()
    {
        var fixture = new WakeupSetup();
        fixture.wakeups.Wait(() => fixture.names.Add("first"));
        fixture.wakeups.Wait(() => fixture.names.Add("second"));
        fixture.wakeups.HandleDeliveryBlock(true);
        fixture.now += 1000;
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Equal(1, fixture.driver.NotificationRequests);

        fixture.wakeups.Resume();
        fixture.wakeups.Resume();

        Assert.Equal(["delivery", "first", "second"], fixture.names);
        Assert.Equal(1, fixture.driver.NotificationRequests);
    }

    [Fact]
    public void should_share_one_timer_if_the_driver_cannot_notify()
    {
        var fixture = new WakeupSetup();
        fixture.driver.CanNotify = false;
        fixture.wakeups.Wait(() => fixture.names.Add("first"));
        fixture.wakeups.Wait(() => fixture.names.Add("second"));
        fixture.now += WakeupSetup.FallbackMilliseconds - 1;
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now++;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(["first", "second"], fixture.names);
        Assert.Equal(1, fixture.driver.NotificationRequests);
    }

    [Fact]
    public void should_keep_the_order_of_writers_that_still_wait()
    {
        var fixture = new WakeupSetup();
        fixture.hasCapacity = false;
        void WaitAgain()
        {
            fixture.names.Add("first");
            fixture.wakeups.Wait(WaitAgain);
        }
        fixture.wakeups.Wait(WaitAgain);
        fixture.wakeups.Wait(() => fixture.names.Add("second"));

        fixture.wakeups.Resume();
        fixture.wakeups.Resume();

        Assert.Equal(["first", "second"], fixture.names);
        Assert.Equal(3, fixture.driver.NotificationRequests);
    }

    [Fact]
    public void should_defer_a_new_wait_when_an_earlier_writer_cancels()
    {
        var fixture = new WakeupSetup();
        IDisposable? second = null;
        fixture.wakeups.Wait(() =>
        {
            fixture.names.Add("first");
            second!.Dispose();
            fixture.wakeups.Wait(() => fixture.names.Add("next turn"));
        });
        second = fixture.wakeups.Wait(() => fixture.names.Add("cancelled"));

        fixture.wakeups.Resume();
        Assert.Equal(["first"], fixture.names);
        Assert.Equal(2, fixture.driver.NotificationRequests);
        fixture.wakeups.Resume();
        Assert.Equal(["first", "next turn"], fixture.names);
    }

    [Fact]
    public void should_release_a_wait_if_the_driver_throws_during_registration()
    {
        var fixture = new WakeupSetup();
        fixture.driver.OnRequest = () => throw new ApplicationException();
        Assert.Throws<ApplicationException>(() =>
            fixture.wakeups.Wait(() => fixture.names.Add("failed"))
        );
        fixture.driver.OnRequest = null;
        fixture.wakeups.Wait(() => fixture.names.Add("next"));

        Assert.Equal(2, fixture.driver.NotificationRequests);
        fixture.wakeups.Resume();
        Assert.Equal(["next"], fixture.names);
    }

    [Fact]
    public void should_wake_a_sibling_registered_during_a_failed_request()
    {
        var fixture = new WakeupSetup();
        fixture.driver.OnRequest = () =>
        {
            fixture.wakeups.Wait(() => fixture.names.Add("sibling"));
            throw new ApplicationException();
        };
        Assert.Throws<ApplicationException>(() =>
            fixture.wakeups.Wait(() => fixture.names.Add("failed"))
        );

        fixture.now += WakeupSetup.FallbackMilliseconds;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(["sibling"], fixture.names);
    }

    [Fact]
    public void should_ignore_a_wait_scheduled_again_during_its_own_request()
    {
        var fixture = new WakeupSetup();
        var wait = new CapacityWait(fixture.wakeups, () => fixture.names.Add("resumed"));
        fixture.driver.OnRequest = wait.Schedule;
        wait.Schedule();

        Assert.Equal(1, fixture.driver.NotificationRequests);
        fixture.wakeups.Resume();
        fixture.wakeups.Resume();
        Assert.Equal(["resumed"], fixture.names);
    }

    [Fact]
    public void should_request_again_for_a_queued_wait_after_a_failed_request()
    {
        var fixture = new WakeupSetup();
        fixture.driver.CanNotify = false;
        var fails = true;
        var clock = new Hub(() => fails ? throw new ApplicationException() : fixture.now);
        var shared = new WriteResumeScheduler(
            clock,
            fixture.driver,
            () => fixture.hasCapacity,
            () => { }
        );
        var wait = new CapacityWait(shared, () => fixture.names.Add("resumed"));
        Assert.Throws<ApplicationException>(wait.Schedule);
        fails = false;
        wait.Schedule();

        Assert.Equal(2, fixture.driver.NotificationRequests);
        fixture.now += WakeupSetup.FallbackMilliseconds;
        clock.RunReadyWork();
        Assert.Equal(["resumed"], fixture.names);
    }

    [Fact]
    public void should_resume_siblings_before_reporting_a_writer_failure()
    {
        var fixture = new WakeupSetup();
        var failure = new ApplicationException();
        fixture.wakeups.Wait(() => throw failure);
        fixture.wakeups.Wait(() => fixture.names.Add("second"));

        Assert.Same(failure, Assert.Throws<ApplicationException>(fixture.wakeups.Resume));
        Assert.Equal(["second"], fixture.names);
        Assert.Equal(1, fixture.driver.NotificationRequests);
        fixture.wakeups.Resume();
        Assert.Equal(["second"], fixture.names);
    }

    [Fact]
    public void should_report_delivery_and_writer_failures_after_the_turn()
    {
        var fixture = new WakeupSetup();
        var delivery = new ApplicationException();
        var writer = new ApplicationException();
        var shared = new WriteResumeScheduler(
            fixture.hub,
            fixture.driver,
            () => fixture.hasCapacity,
            () => throw delivery
        );
        shared.HandleDeliveryBlock(true);
        shared.Wait(() => throw writer);
        shared.Wait(() => fixture.names.Add("second"));

        var failure = Assert.Throws<AggregateException>(shared.Resume);
        Assert.Equal([delivery, writer], failure.InnerExceptions);
        Assert.Equal(["second"], fixture.names);
        Assert.Equal(1, fixture.driver.NotificationRequests);
    }

    [Fact]
    public void should_check_capacity_after_a_writer_failure()
    {
        var fixture = new WakeupSetup();
        fixture.wakeups.Wait(() =>
        {
            fixture.hasCapacity = false;
            throw new ApplicationException();
        });
        fixture.wakeups.Wait(() => fixture.names.Add("second"));
        Assert.Throws<ApplicationException>(fixture.wakeups.Resume);
        Assert.Empty(fixture.names);
        Assert.Equal(2, fixture.driver.NotificationRequests);
        fixture.hasCapacity = true;
        fixture.wakeups.Resume();
        Assert.Equal(["second"], fixture.names);
    }

    [Fact]
    public void should_ignore_cancelled_and_closed_waits()
    {
        var fixture = new WakeupSetup();
        fixture.driver.CanNotify = false;
        fixture.wakeups.Wait(() => fixture.names.Add("cancelled")).Dispose();
        fixture.now += WakeupSetup.FallbackMilliseconds;
        Assert.False(fixture.hub.RunReadyWork());

        IDisposable? second = null;
        fixture.wakeups.Wait(() => second!.Dispose());
        second = fixture.wakeups.Wait(() => fixture.names.Add("cancelled by the first"));
        fixture.wakeups.Resume();

        fixture.wakeups.Wait(() => fixture.names.Add("closed"));
        fixture.wakeups.Close();
        fixture.now += WakeupSetup.FallbackMilliseconds;
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Empty(fixture.names);
    }
}

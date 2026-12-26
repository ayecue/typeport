using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex.Tests.Pressure;

public class WriteWakeupTests : WakeupSetup
{
    [Fact]
    public void should_request_one_notification_instead_of_polling()
    {
        wakeups.Wait(() => names.Add("first"));
        wakeups.Wait(() => names.Add("second"));
        wakeups.HandleDeliveryBlock(true);
        now += 1000;
        Assert.False(hub.RunReadyWork());
        Assert.Equal(1, driver.NotificationRequests);

        wakeups.Resume();
        wakeups.Resume();

        Assert.Equal(["delivery", "first", "second"], names);
        Assert.Equal(1, driver.NotificationRequests);
    }

    [Fact]
    public void should_share_one_timer_if_the_driver_cannot_notify()
    {
        driver.CanNotify = false;
        wakeups.Wait(() => names.Add("first"));
        wakeups.Wait(() => names.Add("second"));
        now += FallbackMilliseconds - 1;
        Assert.False(hub.RunReadyWork());
        now++;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(["first", "second"], names);
        Assert.Equal(1, driver.NotificationRequests);
    }

    [Fact]
    public void should_keep_the_order_of_writers_that_still_wait()
    {
        hasCapacity = false;
        void WaitAgain()
        {
            names.Add("first");
            wakeups.Wait(WaitAgain);
        }
        wakeups.Wait(WaitAgain);
        wakeups.Wait(() => names.Add("second"));

        wakeups.Resume();
        wakeups.Resume();

        Assert.Equal(["first", "second"], names);
        Assert.Equal(3, driver.NotificationRequests);
    }

    [Fact]
    public void should_defer_a_new_wait_when_an_earlier_writer_cancels()
    {
        IDisposable? second = null;
        wakeups.Wait(() =>
        {
            names.Add("first");
            second!.Dispose();
            wakeups.Wait(() => names.Add("next turn"));
        });
        second = wakeups.Wait(() => names.Add("cancelled"));

        wakeups.Resume();
        Assert.Equal(["first"], names);
        Assert.Equal(2, driver.NotificationRequests);
        wakeups.Resume();
        Assert.Equal(["first", "next turn"], names);
    }

    [Fact]
    public void should_release_a_wait_if_the_driver_throws_during_registration()
    {
        driver.OnRequest = () => throw new ApplicationException();
        Assert.Throws<ApplicationException>(() => wakeups.Wait(() => names.Add("failed")));
        driver.OnRequest = null;
        wakeups.Wait(() => names.Add("next"));

        Assert.Equal(2, driver.NotificationRequests);
        wakeups.Resume();
        Assert.Equal(["next"], names);
    }

    [Fact]
    public void should_wake_a_sibling_registered_during_a_failed_request()
    {
        driver.OnRequest = () =>
        {
            wakeups.Wait(() => names.Add("sibling"));
            throw new ApplicationException();
        };
        Assert.Throws<ApplicationException>(() => wakeups.Wait(() => names.Add("failed")));

        now += FallbackMilliseconds;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(["sibling"], names);
    }

    [Fact]
    public void should_ignore_a_wait_scheduled_again_during_its_own_request()
    {
        var wait = new CapacityWait(wakeups, () => names.Add("resumed"));
        driver.OnRequest = wait.Schedule;
        wait.Schedule();

        Assert.Equal(1, driver.NotificationRequests);
        wakeups.Resume();
        wakeups.Resume();
        Assert.Equal(["resumed"], names);
    }

    [Fact]
    public void should_request_again_for_a_queued_wait_after_a_failed_request()
    {
        driver.CanNotify = false;
        var fails = true;
        var clock = new Hub(() => fails ? throw new ApplicationException() : now);
        var shared = new WriteWakeups(clock, driver, () => hasCapacity, () => { });
        var wait = new CapacityWait(shared, () => names.Add("resumed"));
        Assert.Throws<ApplicationException>(wait.Schedule);
        fails = false;
        wait.Schedule();

        Assert.Equal(2, driver.NotificationRequests);
        now += FallbackMilliseconds;
        clock.RunReadyWork();
        Assert.Equal(["resumed"], names);
    }

    [Fact]
    public void should_resume_siblings_before_reporting_a_writer_failure()
    {
        var failure = new ApplicationException();
        wakeups.Wait(() => throw failure);
        wakeups.Wait(() => names.Add("second"));

        Assert.Same(failure, Assert.Throws<ApplicationException>(wakeups.Resume));
        Assert.Equal(["second"], names);
        Assert.Equal(1, driver.NotificationRequests);
        wakeups.Resume();
        Assert.Equal(["second"], names);
    }

    [Fact]
    public void should_report_delivery_and_writer_failures_after_the_turn()
    {
        var delivery = new ApplicationException();
        var writer = new ApplicationException();
        var shared = new WriteWakeups(hub, driver, () => hasCapacity, () => throw delivery);
        shared.HandleDeliveryBlock(true);
        shared.Wait(() => throw writer);
        shared.Wait(() => names.Add("second"));

        var failure = Assert.Throws<AggregateException>(shared.Resume);
        Assert.Equal([delivery, writer], failure.InnerExceptions);
        Assert.Equal(["second"], names);
        Assert.Equal(1, driver.NotificationRequests);
    }

    [Fact]
    public void should_check_capacity_after_a_writer_failure()
    {
        wakeups.Wait(() =>
        {
            hasCapacity = false;
            throw new ApplicationException();
        });
        wakeups.Wait(() => names.Add("second"));
        Assert.Throws<ApplicationException>(wakeups.Resume);
        Assert.Empty(names);
        Assert.Equal(2, driver.NotificationRequests);
        hasCapacity = true;
        wakeups.Resume();
        Assert.Equal(["second"], names);
    }

    [Fact]
    public void should_ignore_cancelled_and_closed_waits()
    {
        driver.CanNotify = false;
        wakeups.Wait(() => names.Add("cancelled")).Dispose();
        now += FallbackMilliseconds;
        Assert.False(hub.RunReadyWork());

        IDisposable? second = null;
        wakeups.Wait(() => second!.Dispose());
        second = wakeups.Wait(() => names.Add("cancelled by the first"));
        wakeups.Resume();

        wakeups.Wait(() => names.Add("closed"));
        wakeups.Close();
        now += FallbackMilliseconds;
        Assert.False(hub.RunReadyWork());
        Assert.Empty(names);
    }
}

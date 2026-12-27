#nullable enable
using System;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class HealthMonitor : IDisposable
{
    private readonly HealthCheck? healthCheck;
    private IDisposable? timer;
    private uint missedChecks;
    private bool activitySinceCheck;
    private Health reportedHealth = Health.Healthy;

    public HealthMonitor(HealthCheck? healthCheck) => this.healthCheck = healthCheck;

    public void Start(Hub hub, Action check)
    {
        if (healthCheck != null)
            timer = hub.ScheduleInterval(healthCheck.Interval, check);
    }

    public void Dispose()
    {
        timer?.Dispose();
        timer = null;
    }

    public void Reset()
    {
        missedChecks = 0;
        activitySinceCheck = false;
    }

    public bool RecordActivity()
    {
        activitySinceCheck = true;
        if (missedChecks == 0)
            return false;
        missedChecks = 0;
        return true;
    }

    public bool Check()
    {
        if (healthCheck == null)
            return false;
        if (activitySinceCheck)
        {
            activitySinceCheck = false;
            return false;
        }
        missedChecks++;
        return true;
    }

    public bool HasTimedOut() => missedChecks > healthCheck!.CloseThreshold;

    public Health GetHealth(ActiveSession? session) =>
        session != null && healthCheck != null && missedChecks > healthCheck.UnhealthyThreshold
            ? Health.Unhealthy
            : Health.Healthy;

    public void Report(ActiveSession? session, ChannelEventSource events, ChannelMonitor? monitor)
    {
        var health = GetHealth(session);
        if (health == reportedHealth)
            return;
        reportedHealth = health;
        if (session == null)
            return;
        monitor?.HandleHealth(health);
        events.RaiseHealth(health);
    }
}

using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

public abstract class RouteSetup : TransportSetup
{
    private protected const int FallbackMilliseconds = 10;
    private const uint Connection = 1;

    // Larger than every other byte of these batches.
    private const byte FirstValue = 0xA0;

    private protected readonly List<string> names = [];

    private protected EndpointRoute AttachRoute(
        uint channel,
        Action? resume = null,
        Func<bool>? needsCapacity = null
    )
    {
        var route = new EndpointRoute(transport, channel, Role.Client, Capabilities.None);
        route.SetCapacityHandler(resume ?? (() => { }), needsCapacity ?? (() => false));
        route.Attach(new RouteOwner(route), null, null);
        return route;
    }

    private protected static bool TryBegin(EndpointRoute route, out FrameTransaction frame) =>
        route.TryBegin(Connection, 0, 100, true, new OutboxEncoder(new BinaryWriter()), out frame);

    private protected static bool TryWrite(EndpointRoute route, byte value)
    {
        if (!TryBegin(route, out var frame))
            return false;
        using (frame)
        {
            frame.Encoder.WriteEncodedMessage(0, null, [value]);
            frame.Commit();
        }
        return true;
    }

    /// <summary>Begins a frame that outlives the callback, which a <see cref="FrameTransaction"/> cannot.</summary>
    private protected FrameEncoder BeginFrame(uint channel) =>
        transport.Writer.TryBegin(null, new SliceRoute(Role.Client, channel, Connection), 0, 100)!;

    /// <summary>
    /// Runs the callback once inside the next capacity check: from the driver's byte query, or from a waiting
    /// endpoint after that query.
    /// </summary>
    private protected void ReenterCheck(bool fromDriver, Action callback)
    {
        if (fromDriver)
        {
            driver.OnCapacity = callback;
            return;
        }
        Action? pending = null;
        var waiting = AttachRoute(
            99,
            needsCapacity: () =>
            {
                var reenter = pending;
                pending = null;
                reenter?.Invoke();
                return false;
            }
        );
        waiting.ScheduleCapacityCheck();
        driver.OnCapacity = () => pending = callback;
    }

    private protected void RunWakeup()
    {
        now += FallbackMilliseconds;
        hub.RunReadyWork();
    }

    private protected byte[] FlushValues()
    {
        transport.Writer.FlushAll();
        var values = driver
            .SentBatches.SelectMany(batch => batch)
            .Where(value => value >= FirstValue)
            .ToArray();
        driver.SentBatches.Clear();
        return values;
    }
}

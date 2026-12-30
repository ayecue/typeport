#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Threading;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;

namespace Typeport.Duplex;

public sealed class Transport : IObservedTransport, IGaugeSource<TransportOccupancy>
{
    private static readonly ConditionalWeakTable<IDriver, object> drivers = new();
    private readonly IDriver driver;
    private readonly bool hasSecurity;
    private readonly TransportSession session;
    private readonly BatchSender sender;
    private readonly ScheduleTarget target;
    private readonly BatchRouter router;
    private readonly ShutdownSignal shutdown;
    private CancellationTokenRegistration? pendingEnd;
    private bool checkingSecurity;

    /// <summary>
    /// Takes ownership of a single-use driver on the hub owner. Attach channels before calling
    /// <see cref="PreparedTransport.Start"/>. Dispose the owner if configuration fails.
    /// Throws an <see cref="InvalidOperationException"/> if the hub has begun to stop. Its inner exception is an
    /// <see cref="OperationCanceledException"/> with the hub's <see cref="Hub.StopToken"/>.
    /// </summary>
    public static PreparedTransport Prepare(
        Hub hub,
        IDriver driver,
        TransportOptions? options = null,
        ITransportSecurity? security = null
    )
    {
        if (hub == null)
            throw new ArgumentNullException(nameof(hub));
        if (driver == null)
            throw new ArgumentNullException(nameof(driver));
        return new PreparedTransport(new Transport(hub, driver, security, options, start: false));
    }

    private static void ClaimDriver(IDriver driver)
    {
        // Any declaration getter can reenter Prepare.
        lock (drivers)
        {
            if (drivers.TryGetValue(driver, out _))
                throw new InvalidOperationException("The driver already belongs to a transport.");
            drivers.Add(driver, new object());
        }
    }

    internal Transport(
        Hub hub,
        IDriver driver,
        ITransportSecurity? security = null,
        TransportOptions? options = null
    )
        : this(hub, driver, security, options, start: true) { }

    private Transport(
        Hub hub,
        IDriver driver,
        ITransportSecurity? security,
        TransportOptions? options,
        bool start
    )
    {
        this.driver = driver;
        hub.Owner.BeginAttach();
        var ownsDriver = false;
        var success = false;
        try
        {
            Hub = hub;
            ClaimDriver(driver);
            ownsDriver = true;
            if (hub.IsStopping)
                throw hub.CreateRefusal();
            Profile = new DriverProfile(driver);
            hasSecurity = security != null;
            session = new TransportSession(security);
            Monitor = TransportMonitor.Create(
                this,
                hub,
                options,
                tracksCompletion: Profile.Completion == WriteCompletion.Tracked,
                reportsFailures: driver is IFailureReports
            );
            var metrics = Monitor?.Metrics;
            sender = new BatchSender(driver, Profile.Completion, session, Disconnect, metrics);
            shutdown = new ShutdownSignal(hub, HasFinished);
            target = new ScheduleTarget(hub, driver, sender, metrics, options?.OrderedStrategy);
            Endpoints = new EndpointTable(Writer, shutdown);
            Writer.SetShutdownCheck(Endpoints.CheckShutdown);
            router = new BatchRouter(hub, Endpoints, metrics);

            if (hub.IsStopping)
                throw hub.CreateRefusal();
            hub.Register(this);
            success = true;
        }
        catch when (ownsDriver)
        {
            try
            {
                driver.Dispose();
            }
            catch
            {
                // Preserve the preparation failure.
            }
            throw;
        }
        finally
        {
            hub.Owner.EndAttach(success);
        }
        if (start)
            Start();
    }

    public Hub Hub { get; }

    internal DriverProfile Profile { get; }

    internal byte[] GetRandomBytes() => driver.GetRandomBytes();

    internal void ValidateRegistration()
    {
        // A driver can disconnect inside Start, before the endpoint table schedules startup.
        if (!sender.IsActive && EndReason is ErrorCode reason)
            throw ChannelException.CreateChannelEnd(reason);
    }

    internal void Start()
    {
        Hub.VerifyOwner();
        if (sender.IsActive || EndReason != null)
            throw new InvalidOperationException("The transport has already started or ended.");
        using var callback = CallbackScope.Enter();
        FailureCategory? failure = null;
        try
        {
            if (Hub.IsStopping)
                throw Hub.CreateRefusal();
            sender.Start();
            if (EndReason != null)
                return;
            // A synchronous reader can deliver Open before the startup turn sends Listen.
            if (!hasSecurity)
                Endpoints.Publish(Hub);
            driver.Start(new DriverReceiver(this));
            if (EndReason != null)
                return;
            if (Hub.IsStopping)
                throw Hub.CreateRefusal();
            failure = FailureCategory.Security;
            var handshake = Endpoints.IsReady ? null : session.StartHandshake();
            failure = null;
            if (Hub.IsStopping)
                throw Hub.CreateRefusal();
            if (EndReason == null && handshake != null)
                sender.SendHandshake(handshake);
            AdvanceStartup();
            if (EndReason == null)
            {
                Endpoints.Start(Hub);
                Endpoints.CheckShutdown();
            }
        }
        catch
        {
            EndAfterFailure(failure);
            throw;
        }
    }

    private void EndAfterFailure(FailureCategory? failure)
    {
        try
        {
            End(
                failure == FailureCategory.Security ? ErrorCode.Insecure : ErrorCode.ConnectionLoss,
                failure
            );
        }
        catch
        {
            // A cleanup callback must not replace the original exception.
        }
    }

    private void AdvanceStartup()
    {
        if (EndReason != null || Endpoints.IsReady || checkingSecurity)
            return;
        bool ready;
        checkingSecurity = true;
        try
        {
            ready = session.CanSend();
        }
        catch
        {
            EndAfterFailure(FailureCategory.Security);
            throw;
        }
        finally
        {
            checkingSecurity = false;
        }
        if (ready && EndReason == null)
            Endpoints.Publish(Hub);
    }

    public ErrorCode? EndReason => session.EndReason;

    /// <summary>Not authenticated: use it only to report the failure.</summary>
    internal byte? PeerCore { get; private set; }

    /// <summary>
    /// Raised on the hub after the last channel closes and tracked output completes, or when the
    /// transport ends. Untracked drivers may still have to write accepted output.
    /// </summary>
    public event Action? OnShutdown
    {
        add => shutdown.OnShutdown += value;
        remove => shutdown.OnShutdown -= value;
    }

    internal TransportMonitor? Monitor { get; }

    internal EndpointTable Endpoints { get; }

    internal TransportWriter Writer => target.Writer;

    internal FragmentOrder Order => target.Work.Order;

    internal bool MatchesSecurity(SecurityLevel? minimum, bool? signed) =>
        session.MatchesSecurity(minimum, signed);

    ITransportObserver? IObservedTransport.Observer => Monitor?.Metrics?.Observer;

    IEventSink? IObservedTransport.Events => Monitor?.Events;

    TransportOccupancy IGaugeSource<TransportOccupancy>.ReadGauges(bool isDetailed) =>
        new TransportOccupancy(
            Writer.OrderedBytes,
            Writer.StrategyBytes,
            Profile.Completion == WriteCompletion.Tracked ? sender.IsPending : null,
            Writer.IsWaitingForCapacity,
            target.Work.AreReadsPaused,
            target.Work.ReadyCount,
            Endpoints.Count
        );

    private bool HasFinished() =>
        EndReason == null
        && Endpoints.IsStarted
        && Endpoints.IsEmpty
        && !sender.HasPendingOutput
        && !Writer.HasOutput();

    internal void Receive(byte[] batch)
    {
        Hub.VerifyOwner();
        if (EndReason != null || !sender.IsActive)
            return;
        using var callback = CallbackScope.Enter();
        Monitor?.Metrics?.RecordReceived(batch.Length);
        byte[]? payload;
        byte[]? reply;
        bool accepted;
        var depth = CallbackScope.Depth;
        try
        {
            accepted = session.TryReceive(batch, out payload, out reply);
        }
        catch when (CallbackScope.Depth == depth)
        {
            EndAfterFailure(FailureCategory.Security);
            throw;
        }
        if (!accepted)
        {
            // Core major 0 is not a valid version.
            if (batch is [not (0 or BatchWriter.CoreMajor), 0, ..])
                PeerCore = batch[0];
            End(
                PeerCore == null ? ErrorCode.Insecure : ErrorCode.VersionMismatch,
                FailureCategory.Security
            );
            return;
        }
        if (EndReason == null && reply != null)
            sender.SendHandshake(reply);
        AdvanceStartup();
        if (EndReason != null)
            return;
        if (payload == null)
        {
            Writer.FlushAll();
            Endpoints.CheckShutdown();
        }
        else if (Endpoints.IsReady)
        {
            try
            {
                router.Receive(payload);
            }
            finally
            {
                target.Work.HandleReceive();
            }
        }
    }

    public void Disconnect() => Disconnect(null);

    /// <param name="failure">Null for an orderly end or an unknown cause.</param>
    public void Disconnect(FailureCategory? failure) =>
        Disconnect(ErrorCode.ConnectionLoss, failure);

    internal void Abort() => Disconnect(ErrorCode.ClosedChannel, null);

    internal void Disconnect(ErrorCode reason, FailureCategory? failure)
    {
        Hub.VerifyOwner();
        if (pendingEnd.HasValue)
            FinishInput();
        else
            End(reason, failure);
    }

    /// <summary>
    /// Posts a driver disconnect from any thread. A queued disconnect runs even if <see cref="Hub.StopAsync"/>
    /// discards ordinary posts. Returns false if the hub no longer accepts cleanup.
    /// </summary>
    public bool PostDisconnect(FailureCategory? failure = null) =>
        Hub.PostCleanup(() => Disconnect(failure));

    /// <summary>
    /// Posts clean EOF after the last complete record. Channels with a pending peer Close finish earlier deliveries
    /// on the hub's dispatch budget. A disconnect or hub stop can interrupt them.
    /// </summary>
    internal bool PostEndOfStream() =>
        Hub.PostCleanup(() => End(ErrorCode.ConnectionLoss, null, isEndOfStream: true));

    internal void CompleteWrite(ulong sequence)
    {
        Hub.VerifyOwner();
        if (EndReason != null)
            return;
        using var callback = CallbackScope.Enter();
        var wasPending = sender.IsPending;
        sender.CompleteWrite(sequence);
        if (wasPending && !sender.IsPending)
            ContinueWrites();
    }

    internal void ResumeWrites()
    {
        Hub.VerifyOwner();
        if (EndReason != null)
            return;
        using var callback = CallbackScope.Enter();
        sender.ResumeWrites();
        ContinueWrites();
    }

    private void ContinueWrites()
    {
        if (EndReason != null)
            return;
        try
        {
            Writer.ResumeWrites();
        }
        finally
        {
            Endpoints.CheckShutdown();
        }
    }

    public void CloseAll(ErrorCode reason)
    {
        Hub.VerifyOwner();
        using var callback = CallbackScope.Enter();
        var failure = new CallbackFailure();
        failure.Invoke(() => Endpoints.CloseAll(reason, false));
        failure.Invoke(Writer.FlushAll);
        failure.ThrowOnFailure();
    }

    private void End(ErrorCode reason, FailureCategory? cause, bool isEndOfStream = false)
    {
        if (EndReason != null)
            return;
        using var callback = CallbackScope.Enter();
        session.End(reason);
        // Strategies, the driver and channels can throw. The connection has already ended.
        var failure = new CallbackFailure();
        if (Monitor != null)
            failure.Invoke(() => Monitor.BeginEnd(reason, cause));
        failure.Invoke(Writer.Clear);
        router.Clear();
        if (isEndOfStream && !Hub.IsStopping && Endpoints.HasPendingPeerClose())
        {
            // Closing siblings releases incomplete fragments and requests waiting for output. No further input
            // or write wakeup can arrive. StopAsync may discard the dispatch turn, so retain its cleanup separately.
            pendingEnd = Hub.StopToken.Register(() => Hub.PostCleanup(FinishInput));
            failure.Invoke(() =>
                Endpoints.CloseAll(reason, disconnect: true, deferPeerClose: true)
            );
            if (pendingEnd.HasValue)
                target.Work.AddReady(new DispatchEntry(FinishInput));
        }
        else
            FinishEnd(reason, ref failure);
        failure.ThrowOnFailure();
    }

    private void FinishInput()
    {
        if (pendingEnd is not CancellationTokenRegistration registration)
            return;
        pendingEnd = null;
        registration.Dispose();
        using var callback = CallbackScope.Enter();
        var failure = new CallbackFailure();
        FinishEnd(ErrorCode.ConnectionLoss, ref failure);
        failure.ThrowOnFailure();
    }

    private void FinishEnd(ErrorCode reason, ref CallbackFailure failure)
    {
        failure.Invoke(target.Work.Clear);
        failure.Invoke(() => Endpoints.CloseAll(reason, reason == ErrorCode.ConnectionLoss));
        failure.Invoke(driver.Dispose);
        if (Monitor != null)
            failure.Invoke(Monitor.FinishEnd);
        failure.Invoke(shutdown.Raise);
    }

    public TStrategy RegisterStrategy<TStrategy>(TStrategy strategy)
        where TStrategy : class, Strategy.IDeliveryStrategy
    {
        Hub.VerifyOwner();
        if (EndReason != null || (Profile.Capabilities & Capabilities.Persistent) == 0)
            throw ChannelException.CreateUnavailable();
        Writer.Register(strategy);
        return strategy;
    }
}

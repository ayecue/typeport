#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;
using System.Net;
using System.Net.Sockets;
using System.Threading;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>
/// Multiplexes TCP socket reads across a small pool of dedicated selector threads using <see cref="Socket.Select"/>
/// (backed by <c>poll()</c> on Unix). Ready sockets are drained and handed to the hub inline on the selector thread,
/// avoiding both per-connection OS threads (500+ threads) and ThreadPool dispatch overhead per read.
/// </summary>
internal sealed class SocketSelector
{
    internal const int DefaultMaxSocketsPerSelector = 512;
    private const int WakeRetryMilliseconds = 10;
    private const int ReadBytes = 64 * 1024;

    private static readonly object poolGate = new();
    private static readonly List<SocketSelector> selectors = new();
    private static int maxSocketsPerSelector = DefaultMaxSocketsPerSelector;
    private static Func<SocketError>? sendWakeOverride;

    private readonly object syncRoot = new();
    private readonly object wakeGate = new();
    private readonly List<BatchReader> readers = new();
    private readonly Socket wakeReceiver;
    private readonly Socket wakeSender;
    private readonly byte[] wakeByte = new byte[1];
    private readonly byte[] wakeDrain = new byte[64];
    private Timer? wakeRetryTimer;
    private int readersVersion;
    private bool hasWakeSignal;
    private bool isExiting;

    /// <summary>Capacity per selector thread; overridable in tests to exercise pool boundaries without 500+ FDs.</summary>
    internal static int MaxSocketsPerSelector
    {
        get => Volatile.Read(ref maxSocketsPerSelector);
        set => Volatile.Write(ref maxSocketsPerSelector, value);
    }

    /// <summary>Optional test hook to simulate transient wake-socket send failures.</summary>
    internal static Func<SocketError>? SendWakeOverride
    {
        get => Volatile.Read(ref sendWakeOverride);
        set => Volatile.Write(ref sendWakeOverride, value);
    }

    internal static int ActiveSelectorCount
    {
        get
        {
            lock (poolGate)
                return selectors.Count;
        }
    }

    private SocketSelector()
    {
        wakeReceiver = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
        wakeReceiver.Bind(new IPEndPoint(IPAddress.Loopback, 0));
        wakeReceiver.Blocking = false;

        wakeSender = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
        wakeSender.Connect((IPEndPoint)wakeReceiver.LocalEndPoint!);
        wakeSender.Blocking = false;
    }

    public static void Attach(BatchReader reader)
    {
        SocketSelector? selector;
        var shouldStart = false;
        lock (poolGate)
        {
            selector = FindAvailable();
            if (selector == null)
            {
                selector = new SocketSelector();
                selectors.Add(selector);
                shouldStart = true;
            }
            reader.AttachWake(selector.Wake);
            lock (selector.syncRoot)
            {
                selector.readers.Add(reader);
                Volatile.Write(ref selector.readersVersion, selector.readersVersion + 1);
            }
        }
        if (shouldStart)
            new Thread(selector.Run) { IsBackground = true, Name = "duplex socket reader" }.Start();
        else
            selector.Wake();
    }

    private static SocketSelector? FindAvailable()
    {
        SocketSelector? best = null;
        var bestCount = MaxSocketsPerSelector;
        foreach (var candidate in selectors)
        {
            int count;
            lock (candidate.syncRoot)
            {
                if (candidate.isExiting)
                    continue;
                count = candidate.readers.Count;
            }
            if (count < bestCount)
            {
                best = candidate;
                bestCount = count;
            }
        }
        return best;
    }

    public void Wake()
    {
        lock (wakeGate)
        {
            if (hasWakeSignal || isExiting)
                return;
            var error = TrySendWake();
            if (error == SocketError.Success || error == SocketError.WouldBlock)
            {
                hasWakeSignal = true;
                return;
            }
            // Leave hasWakeSignal false so subsequent Wake() calls are never suppressed, and schedule
            // a one-shot retry so a blocked Select() cannot stall indefinitely after a transient error.
            ScheduleWakeRetry();
        }
    }

    private SocketError TrySendWake()
    {
        var sendOverride = Volatile.Read(ref sendWakeOverride);
        try
        {
            if (sendOverride != null)
            {
                var overrideError = sendOverride();
                if (overrideError != SocketError.Success)
                    return overrideError;
            }
            var byteCount = wakeSender.Send(wakeByte, 0, 1, SocketFlags.None, out var error);
            if (error != SocketError.Success)
                return error;
            return byteCount > 0 ? SocketError.Success : SocketError.TryAgain;
        }
        catch (ObjectDisposedException)
        {
            return SocketError.Shutdown;
        }
        catch (SocketException error)
        {
            return error.SocketErrorCode;
        }
        catch (Exception)
        {
            return SocketError.SocketError;
        }
    }

    private void ScheduleWakeRetry()
    {
        if (isExiting || wakeRetryTimer != null)
            return;
        wakeRetryTimer = new Timer(
            static state => ((SocketSelector)state!).RetryWake(),
            this,
            WakeRetryMilliseconds,
            Timeout.Infinite
        );
    }

    private void RetryWake()
    {
        lock (wakeGate)
        {
            wakeRetryTimer?.Dispose();
            wakeRetryTimer = null;
            if (hasWakeSignal || isExiting)
                return;
        }
        Wake();
    }

    private void Run()
    {
        var readBuffer = ArrayPool<byte>.Shared.Rent(ReadBytes);
        var capacity = Math.Min(MaxSocketsPerSelector, 64);
        var snapshot = new List<BatchReader>(capacity);
        var pollSockets = new List<Socket>(capacity + 1);
        var socketMap = new Dictionary<Socket, BatchReader>(capacity);
        var readersToFinish =
            new List<(BatchReader Reader, FailureCategory? Failure, bool IsEof)>();
        var snapshotVersion = -1;

        try
        {
            while (true)
            {
                var latestVersion = Volatile.Read(ref readersVersion);
                if (latestVersion != snapshotVersion)
                {
                    snapshot.Clear();
                    var isEmpty = false;
                    lock (syncRoot)
                    {
                        snapshotVersion = readersVersion;
                        if (readers.Count == 0)
                            isEmpty = true;
                        else
                            snapshot.AddRange(readers);
                    }
                    if (isEmpty)
                    {
                        lock (poolGate)
                        {
                            lock (syncRoot)
                            {
                                snapshotVersion = readersVersion;
                                if (readers.Count == 0)
                                {
                                    lock (wakeGate)
                                    {
                                        isExiting = true;
                                        wakeRetryTimer?.Dispose();
                                        wakeRetryTimer = null;
                                    }
                                    selectors.Remove(this);
                                    break;
                                }
                                snapshot.AddRange(readers);
                            }
                        }
                    }
                    socketMap.Clear();
                    for (var index = 0; index < snapshot.Count; index++)
                        socketMap[snapshot[index].Socket!] = snapshot[index];
                }

                pollSockets.Clear();
                pollSockets.Add(wakeReceiver);

                for (var index = 0; index < snapshot.Count; index++)
                {
                    var reader = snapshot[index];
                    if (reader.TryDrainTail(out var failure, out var isEof))
                    {
                        readersToFinish.Add((reader, failure, isEof));
                        continue;
                    }
                    if (!reader.CanPollSocket())
                        continue;
                    pollSockets.Add(reader.Socket!);
                }

                if (readersToFinish.Count > 0)
                {
                    FinishReaders(readersToFinish);
                    continue;
                }

                try
                {
                    Socket.Select(pollSockets, null, null, -1);
                }
                catch (Exception)
                {
                    // A socket in pollSockets was disposed concurrently; find and remove any closed ones.
                    for (var index = 0; index < snapshot.Count; index++)
                    {
                        var reader = snapshot[index];
                        if (reader.IsClosed || IsDisposed(reader.Socket!))
                            readersToFinish.Add((reader, null, false));
                    }
                    if (readersToFinish.Count > 0)
                        FinishReaders(readersToFinish);
                    DrainWakeup();
                    continue;
                }

                for (var index = 0; index < pollSockets.Count; index++)
                {
                    var ready = pollSockets[index];
                    if (ReferenceEquals(ready, wakeReceiver))
                    {
                        DrainWakeup();
                        continue;
                    }
                    if (!socketMap.TryGetValue(ready, out var reader))
                        continue;
                    if (
                        reader.ReadSocketInline(
                            readBuffer,
                            ReadBytes,
                            out var failure,
                            out var isEof
                        )
                    )
                        readersToFinish.Add((reader, failure, isEof));
                }

                if (readersToFinish.Count > 0)
                    FinishReaders(readersToFinish);
            }
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(readBuffer);
            lock (wakeGate)
            {
                wakeRetryTimer?.Dispose();
                wakeRetryTimer = null;
            }
            DisposeQuietly(wakeSender);
            DisposeQuietly(wakeReceiver);
        }
    }

    private void FinishReaders(
        List<(BatchReader Reader, FailureCategory? Failure, bool IsEof)> readersToFinish
    )
    {
        lock (syncRoot)
        {
            foreach (var item in readersToFinish)
                readers.Remove(item.Reader);
            Volatile.Write(ref readersVersion, readersVersion + 1);
        }
        foreach (var item in readersToFinish)
            item.Reader.FinishInline(item.Failure, item.IsEof);
        readersToFinish.Clear();
    }

    private void DrainWakeup()
    {
        lock (wakeGate)
        {
            try
            {
                while (
                    wakeReceiver.Receive(
                        wakeDrain,
                        0,
                        wakeDrain.Length,
                        SocketFlags.None,
                        out var error
                    ) > 0
                )
                {
                    if (error != SocketError.Success)
                        break;
                }
            }
            catch (Exception)
            {
                // Ignore shutdown errors on the loopback wakeup socket.
            }
            hasWakeSignal = false;
        }
    }

    private static bool IsDisposed(Socket socket)
    {
        try
        {
            return socket.Handle == IntPtr.Zero;
        }
        catch (ObjectDisposedException)
        {
            return true;
        }
        catch (SocketException)
        {
            return true;
        }
    }

    private static void DisposeQuietly(Socket socket)
    {
        try
        {
            socket.Dispose();
        }
        catch (Exception)
        {
            // Best-effort cleanup on selector exit.
        }
    }
}

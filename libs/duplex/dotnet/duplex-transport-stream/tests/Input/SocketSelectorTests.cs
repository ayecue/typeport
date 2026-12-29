using System.Net;
using System.Net.Sockets;
using Typeport.Duplex.Internal.IO.Stream;

namespace Typeport.Duplex.IO.Stream.Tests.Input;

[Collection("SocketSelector")]
public class SocketSelectorTests
{
    private static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(8);

    [Fact]
    public void should_scale_selectors_across_boundaries_preserve_pause_and_exit_cleanly()
    {
        var hub = new Hub();
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();

        var previousMax = SocketSelector.MaxSocketsPerSelector;
        SocketSelector.MaxSocketsPerSelector = 4;
        try
        {
            foreach (var clients in new[] { 1, 4, 5, 10, 3 })
            {
                var connections =
                    new List<(TcpClient Client, StreamDriver Driver, Receiver Receiver)>();
                try
                {
                    for (var index = 0; index < clients; index++)
                    {
                        var client = new TcpClient { NoDelay = true };
                        client.Connect((IPEndPoint)listener.LocalEndpoint);
                        var driver = StreamDriver.CreateFromTcpClient(
                            listener.AcceptTcpClient(),
                            DriverRoles.Provider
                        );
                        var receiver = new Receiver(hub);
                        driver.Start(receiver);
                        connections.Add((client, driver, receiver));
                    }

                    Assert.True(
                        SocketSelector.ActiveSelectorCount >= (clients + 3) / 4,
                        $"expected at least {(clients + 3) / 4} selectors for {clients} clients"
                    );

                    var input = Enumerable
                        .Range(0, 40)
                        .SelectMany(value => new byte[] { 1, (byte)value })
                        .ToArray();
                    foreach (var connection in connections)
                        connection.Client.GetStream().Write(input);

                    // Pause every third connection before draining the hub so only the initial 8 records arrive.
                    foreach (var connection in connections.Where((_, i) => i % 3 == 0))
                        ((IReadControl)connection.Driver).PauseReading();

                    Assert.True(
                        SpinWait.SpinUntil(
                            () =>
                            {
                                hub.RunReadyWork();
                                return connections
                                    .Where((_, i) => i % 3 != 0)
                                    .All(c => c.Receiver.Count == 40);
                            },
                            WaitLimit
                        ),
                        "sibling connections should progress while others are paused"
                    );

                    foreach (var connection in connections.Where((_, i) => i % 3 == 0))
                    {
                        Assert.InRange(connection.Receiver.Count, 0, InputGate.MaxRecords);
                        ((IReadControl)connection.Driver).ResumeReading();
                    }

                    Assert.True(
                        SpinWait.SpinUntil(
                            () =>
                            {
                                hub.RunReadyWork();
                                return connections.All(c => c.Receiver.Count == 40);
                            },
                            WaitLimit
                        ),
                        "resumed connections should drain all records in order"
                    );

                    foreach (var connection in connections)
                    {
                        connection.Client.GetStream().Write([1, 40]);
                        connection.Client.Client.Shutdown(SocketShutdown.Send);
                    }

                    Assert.True(
                        SpinWait.SpinUntil(
                            () =>
                            {
                                hub.RunReadyWork();
                                return connections.All(c =>
                                    c.Receiver.CleanEof && c.Receiver.Count == 41
                                );
                            },
                            WaitLimit
                        ),
                        "all connections should observe clean EOF after final record"
                    );
                }
                finally
                {
                    foreach (var connection in connections)
                    {
                        connection.Driver.Dispose();
                        connection.Client.Dispose();
                    }
                }
            }
        }
        finally
        {
            SocketSelector.MaxSocketsPerSelector = previousMax;
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_recover_after_a_failed_wake_send(bool throwError)
    {
        var hub = new Hub();
        using var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        using var client = new TcpClient { NoDelay = true };
        client.Connect((IPEndPoint)listener.LocalEndpoint);
        using var driver = StreamDriver.CreateFromTcpClient(
            listener.AcceptTcpClient(),
            DriverRoles.Provider
        );
        var receiver = new Receiver(hub);
        driver.Start(receiver);

        // Pause reading before data arrives so resuming relies entirely on Wake().
        ((IReadControl)driver).PauseReading();
        client.GetStream().Write([1, 0]);
        Thread.Sleep(50);
        hub.RunReadyWork();
        Assert.Equal(0, receiver.Count);

        var remainingFailures = 2;
        SocketSelector.SendWakeOverride = () =>
        {
            if (Interlocked.Decrement(ref remainingFailures) >= 0)
            {
                if (throwError)
                    throw new SocketException((int)SocketError.NoBufferSpaceAvailable);
                return SocketError.NoBufferSpaceAvailable;
            }
            return SocketError.Success;
        };
        try
        {
            // ResumeReading triggers Wake() which fails twice, then succeeds via automatic retry without stalling.
            ((IReadControl)driver).ResumeReading();
            Assert.True(
                SpinWait.SpinUntil(
                    () =>
                    {
                        hub.RunReadyWork();
                        return receiver.Count == 1;
                    },
                    WaitLimit
                ),
                "selector should recover after transient wake send failures"
            );
        }
        finally
        {
            SocketSelector.SendWakeOverride = null;
        }
    }

    private sealed class Receiver(Hub hub) : IDriverReceiver
    {
        public Hub Hub => hub;
        public int Count { get; private set; }
        public bool CleanEof { get; private set; }

        public void Receive(byte[] data)
        {
            Assert.True(Hub.IsCurrent);
            Assert.Single(data);
            Assert.Equal((byte)Count, data[0]);
            Assert.False(CleanEof);
            Count++;
        }

        public void CompleteWrite(ulong sequence) => throw new NotSupportedException();

        public void ResumeWrites() => throw new NotSupportedException();

        public void Disconnect(ErrorCode reason, FailureCategory? failure) { }

        public bool PostDisconnect(ErrorCode reason, FailureCategory? failure) =>
            Hub.Post(() => Disconnect(reason, failure));

        public bool PostEndOfStream() => Hub.Post(() => CleanEof = true);
    }
}

#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using Typeport.Duplex.Internal.Provider.Driver.Http;

namespace Typeport.Duplex.Provider.Driver.Http;

public sealed partial class HttpProvider : IDisposable
{
    private readonly Hub hub;
    private readonly ProviderHttpOptions options;
    private readonly Action<Transport> configure;
    private readonly TransportOptions? transportOptions;
    private readonly ITransportSecurity? security;
    private readonly object sync = new();
    private readonly Dictionary<string, Connection> sessions = new();
    private readonly Stopwatch clock = Stopwatch.StartNew();
    private readonly Timer timer;
    private readonly CancellationTokenRegistration registration;
    private readonly CancellationTokenSource stop = new();
    private bool closed;
    private int requests;

    public HttpProvider(
        Hub hub,
        ProviderHttpOptions options,
        Action<Transport> configure,
        TransportOptions? transportOptions = null,
        ITransportSecurity? security = null
    )
    {
        this.hub = hub ?? throw new ArgumentNullException(nameof(hub));
        this.options = options ?? throw new ArgumentNullException(nameof(options));
        this.configure = configure ?? throw new ArgumentNullException(nameof(configure));
        this.transportOptions = transportOptions;
        this.security = security;
        var interval = Math.Min(1000, options.IdleMilliseconds);
        timer = new Timer(_ => CloseIdleSessions(), null, interval, interval);
        registration = hub.StopToken.Register(Dispose);
    }

    private Connection? Open()
    {
        lock (sync)
        {
            if (closed || sessions.Count >= options.MaxTransports)
                return null;
            var session = new Connection(options.Mode, options.MaxBacklogBytes, Remove)
            {
                Requests = 1,
            };
            sessions.Add(session.Id, session);
            return session;
        }
    }

    private Connection? Find(string id)
    {
        lock (sync)
        {
            if (!sessions.TryGetValue(id, out var session))
                return null;
            session.Requests++;
            return session;
        }
    }

    private void Release(Connection session)
    {
        lock (sync)
        {
            session.Requests--;
            session.LastActivity = clock.ElapsedMilliseconds;
        }
    }

    private void Remove(Connection session)
    {
        lock (sync)
            sessions.Remove(session.Id);
    }

    private void CloseIdleSessions()
    {
        Connection[] idleConnections;
        lock (sync)
        {
            var deadline = clock.ElapsedMilliseconds - options.IdleMilliseconds;
            idleConnections = sessions
                .Values.Where(s => s.Requests == 0 && s.LastActivity <= deadline)
                .ToArray();
            foreach (var session in idleConnections)
                sessions.Remove(session.Id);
        }
        foreach (var session in idleConnections)
            session.Close();
    }

    public void Dispose()
    {
        Connection[] active;
        lock (sync)
        {
            if (closed)
                return;
            closed = true;
            active = sessions.Values.ToArray();
            sessions.Clear();
        }
        timer.Dispose();
        registration.Dispose();
        stop.Cancel();
        foreach (var session in active)
            session.Close();
    }
}

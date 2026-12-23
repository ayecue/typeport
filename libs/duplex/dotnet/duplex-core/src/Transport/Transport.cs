#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Typecast.Binary.Errors;

namespace Typeport.Duplex;

public interface IDriver
{
    string Name { get; }

    void Send(byte[] batch);

    byte[] GetRandomBytes();
}

public interface IQueuingDriver : IDriver
{
    /// <summary>Counts toward the limit on bytes awaiting transmission.</summary>
    long QueuedBytes { get; }
}

internal readonly struct InboundSlice
{
    public InboundSlice(byte[] batch, Slice slice, uint connection, byte core)
    {
        Batch = batch;
        Slice = slice;
        Connection = connection;
        Core = core;
    }

    public byte[] Batch { get; }

    public Slice Slice { get; }

    public uint Connection { get; }

    public byte Core { get; }
}

internal interface IEndpoint
{
    void Receive(InboundSlice slice);

    void HandleDisconnect();

    void Close(ErrorCode reason);
}

public sealed class Transport
{
    private readonly Dictionary<ulong, IEndpoint> endpoints = new Dictionary<ulong, IEndpoint>();
    private readonly InboundAliasTable aliases = new InboundAliasTable();
    private readonly Egress egress = new Egress();
    private readonly IQueuingDriver? queuingDriver;
    private readonly Queue<Action> work = new Queue<Action>();
    private bool isAwaitingTurn;
    private readonly List<BacklogEntry> backlog = new List<BacklogEntry>();
    private readonly ITransportSecurity? security;
    private readonly ISecureSession? session;
    private readonly Action<byte[]> send;

    public Transport(Hub hub, IDriver driver, ITransportSecurity? security = null)
    {
        Hub = hub;
        Driver = driver;
        queuingDriver = driver as IQueuingDriver;
        this.security = security;
        session = security?.CreateSession(BatchWriter.CoreMajor);
        send = session == null ? driver.Send : batch => driver.Send(session.Seal(batch));

        var handshake = session?.StartHandshake();
        if (handshake != null)
        {
            hub.Post(() => SendHandshake(handshake));
        }
    }

    public Hub Hub { get; }

    public IDriver Driver { get; }

    public ErrorCode? EndReason { get; private set; }

    /// <summary>Batches queued until the handshake completes are excluded.</summary>
    internal bool IsIdle => !CanSend || egress.IsEmpty;

    internal bool HasCapacity => egress.HasCapacity(queuingDriver?.QueuedBytes ?? 0);

    internal bool HasWork => work.Count > 0;

    private bool CanSend => EndReason == null && session?.IsReady != false;

    public void Receive(byte[] batch)
    {
        if (EndReason != null)
        {
            return;
        }
        var openedBatch = session == null ? batch : ReceiveSecured(session, batch);
        var reader = openedBatch == null ? null : BatchReader.CreateFromBytes(openedBatch);
        if (reader == null)
        {
            return;
        }
        Hub.BeginReceive();
        try
        {
            RouteBatch(openedBatch!, reader);
        }
        finally
        {
            Hub.EndReceive();
        }
    }

    /// <summary>Handles at least one message, then stops at <paramref name="deadline"/>.</summary>
    internal int HandleWork(int limit, long deadline)
    {
        var handledCount = 0;
        try
        {
            while (work.Count > 0 && handledCount < limit)
            {
                if (handledCount > 0 && Hub.Now >= deadline)
                {
                    break;
                }
                handledCount++;
                work.Dequeue()();
            }
        }
        finally
        {
            isAwaitingTurn = work.Count > 0;
        }
        return handledCount;
    }

    private void AddWork(Action task)
    {
        work.Enqueue(task);
        if (!isAwaitingTurn)
        {
            isAwaitingTurn = true;
            Hub.AddTransportWithWork(this);
        }
    }

    private byte[]? ReceiveSecured(ISecureSession session, byte[] received)
    {
        if (!session.TryReceive(received, out var batch, out var reply))
        {
            End(ErrorCode.Insecure);
            return null;
        }
        if (reply != null)
        {
            Driver.Send(reply);
        }
        if (batch == null)
        {
            FlushAll();
        }
        return batch;
    }

    private void SendHandshake(byte[] handshake)
    {
        if (EndReason == null)
        {
            Driver.Send(handshake);
        }
    }

    /// <summary>Code generated before 0.6 does not specify whether batches must be signed, so it is rejected.</summary>
    internal bool MatchesSecurity(ProtocolDefinition protocol) =>
        protocol.Security == null
        || (
            security != null
            && security.Level >= protocol.Security
            && protocol.RequiresSignedBatches is { } requiresSignedBatches
            && (!requiresSignedBatches || security.SignsBatches)
        );

    private void RouteBatch(byte[] batch, BatchReader reader)
    {
        for (; ; )
        {
            Slice? slice;
            try
            {
                slice = reader.ReadNext();
            }
            catch (DecodeException)
            {
                return;
            }
            if (slice == null)
            {
                return;
            }
            var route = aliases.GetRoute(slice.Value.Key);
            if (route == null)
            {
                continue;
            }
            var local = route.Value.From == Role.Client ? Role.Provider : Role.Client;
            if (
                endpoints.TryGetValue(
                    (ulong)route.Value.Channel * 2 + (ulong)local,
                    out var endpoint
                )
            )
            {
                endpoint.Receive(
                    new InboundSlice(batch, slice.Value, route.Value.Connection, reader.Core)
                );
            }
        }
    }

    public void Disconnect() => End(ErrorCode.ConnectionLoss);

    public void CloseAll(ErrorCode reason)
    {
        foreach (var endpoint in new List<IEndpoint>(endpoints.Values))
        {
            endpoint.Close(reason);
        }
        FlushAll();
    }

    private void End(ErrorCode reason)
    {
        if (EndReason != null)
        {
            return;
        }
        EndReason = reason;
        aliases.Clear();
        egress.Clear();
        work.Clear();
        backlog.Clear();
        foreach (var endpoint in new List<IEndpoint>(endpoints.Values))
        {
            if (reason == ErrorCode.ConnectionLoss)
            {
                endpoint.HandleDisconnect();
            }
            else
            {
                endpoint.Close(reason);
            }
        }
    }

    internal Action Attach(uint channel, Role role, IEndpoint endpoint)
    {
        var key = (ulong)channel * 2 + (ulong)role;
        if (endpoints.ContainsKey(key))
        {
            throw new InvalidOperationException(
                $"the transport already has a {role} of the channel {channel}"
            );
        }
        endpoints[key] = endpoint;
        return () =>
        {
            if (endpoints.TryGetValue(key, out var current) && current == endpoint)
            {
                endpoints.Remove(key);
                FlushAll();
            }
        };
    }

    internal FrameEncoder Begin(SliceRoute route, ushort minor, long maxFrame) =>
        egress.Begin(route, minor, maxFrame, queuingDriver?.QueuedBytes ?? 0);

    internal void Commit()
    {
        if (!egress.CommitFrame())
        {
            return;
        }
        if (egress.IsFull)
        {
            Flush();
        }
        Hub.HandleWrite(this);
    }

    internal void Enqueue(Action task)
    {
        if (backlog.Count == 0)
        {
            AddWork(task);
            return;
        }
        var index = backlog.FindIndex(entry => entry.Owner != null && entry.IsFilled);
        backlog.Insert(index == -1 ? backlog.Count : index, new BacklogEntry(null, task));
    }

    /// <summary>Queues subsequent work behind the notification fragment owned by <paramref name="owner"/>.</summary>
    internal void AddFragmentMark(object owner) => backlog.Add(new BacklogEntry(owner, null));

    internal void FillFragmentMark(object owner)
    {
        var index = backlog.FindIndex(entry => entry.Owner == owner);
        if (index != -1)
        {
            backlog[index] = new BacklogEntry(owner, null, true);
        }
    }

    internal void RemoveFragmentMark(object owner)
    {
        var index = backlog.FindIndex(entry => entry.Owner == owner);
        if (index == -1)
        {
            return;
        }
        backlog.RemoveAt(index);
        var count = backlog.FindIndex(entry => entry.Owner != null);
        if (count == -1)
        {
            count = backlog.Count;
        }
        for (var position = 0; position < count; position++)
        {
            AddWork(backlog[position].Task!);
        }
        backlog.RemoveRange(0, count);
    }

    internal void Release(SliceRoute route) => egress.Aliases.Release(route);

    internal void Flush()
    {
        if (CanSend)
        {
            egress.Flush(send);
        }
    }

    internal void FlushAll()
    {
        while (!IsIdle)
        {
            Flush();
        }
    }
}

internal readonly struct BacklogEntry
{
    public BacklogEntry(object? owner, Action? task, bool isFilled = false)
    {
        Owner = owner;
        Task = task;
        IsFilled = isFilled;
    }

    public object? Owner { get; }

    public Action? Task { get; }

    public bool IsFilled { get; }
}

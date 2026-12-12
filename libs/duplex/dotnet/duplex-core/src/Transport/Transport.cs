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
    private readonly Queue<Action> work = new Queue<Action>();
    private readonly List<BacklogEntry> backlog = new List<BacklogEntry>();

    public Transport(Hub hub, IDriver driver)
    {
        Hub = hub;
        Driver = driver;
    }

    public Hub Hub { get; }

    public IDriver Driver { get; }

    public ErrorCode? EndReason { get; private set; }

    internal bool IsIdle => egress.IsEmpty;

    public void Receive(byte[] batch)
    {
        if (EndReason != null)
        {
            return;
        }
        var reader = BatchReader.CreateFromBytes(batch);
        if (reader != null)
        {
            RouteBatch(batch, reader);
        }
        while (work.Count > 0)
        {
            work.Dequeue()();
        }
    }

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
        egress.Begin(route, minor, maxFrame);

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
            work.Enqueue(task);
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
            work.Enqueue(backlog[position].Task!);
        }
        backlog.RemoveRange(0, count);
    }

    internal void Release(SliceRoute route) => egress.Aliases.Release(route);

    internal void Flush()
    {
        if (EndReason != null)
        {
            return;
        }
        egress.Flush(Driver.Send);
    }

    internal void FlushAll()
    {
        while (EndReason == null && !egress.IsEmpty)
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

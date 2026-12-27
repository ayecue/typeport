#nullable enable
using System;
using System.Collections.Generic;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;

namespace Typeport.Duplex.Internal.Network;

internal sealed class FragmentOrder
{
    private readonly TransportWork work;
    private readonly List<FragmentMark> marks = new();
    private readonly InputRetention entries = new();
    private int first;

    public FragmentOrder(TransportWork work) => this.work = work;

    public FragmentMark Reserve(EndpointDispatch? owner = null)
    {
        var mark = new FragmentMark(entries.Position + entries.Count, owner);
        marks.Add(mark);
        return mark;
    }

    public void Enqueue(Action task, Frame? frame = null) => Add(new DispatchEntry(task, frame));

    public void Add(DispatchEntry entry, FragmentMark? mark = null)
    {
        if (marks.Count == 0)
            work.AddReady(entry);
        else if (
            mark != null
            && mark.Owner == entry.Owner
            && !mark.IsReleased
            && mark.Message == null
        )
        {
            // An assembled message fills its own buffer, so there is nothing to compact.
            mark.Message = entry;
        }
        else
            entries.Enqueue(entry);
    }

    public void Release(FragmentMark mark, EndpointDispatch? owner = null)
    {
        if (marks.Count == 0 || mark.IsReleased || mark.Owner != owner)
            return;
        mark.IsReleased = true;
        if (marks[first] != mark)
        {
            if (mark.Message == null)
                marks.Remove(mark);
            return;
        }
        ReleaseReady();
    }

    public void Revoke(EndpointDispatch owner)
    {
        try
        {
            // Retain the first position until its prefix moves, even when it has no message.
            var next = first;
            for (var index = first; index < marks.Count; index++)
            {
                var mark = marks[index];
                if (mark.Owner == owner)
                {
                    mark.IsReleased = true;
                    if (index != first && mark.Message == null)
                        continue;
                }
                marks[next++] = mark;
            }
            if (next < marks.Count)
                marks.RemoveRange(next, marks.Count - next);
            if (first < marks.Count && marks[first].IsReleased)
                ReleaseReady();
        }
        finally
        {
            work.ResumeDispatch(owner);
        }
    }

    private void ReleaseReady()
    {
        // Move the entire prefix before scheduling: PauseReading can deliver more input synchronously.
        var ready = work.ReadyCount;
        while (first < marks.Count && marks[first].IsReleased)
        {
            var current = marks[first++];
            if (current.Message is DispatchEntry message)
            {
                work.Enqueue(message);
                current.Message = null;
            }
            var end =
                first < marks.Count ? marks[first].Position : entries.Position + entries.Count;
            while (entries.Position < end)
                work.Enqueue(entries.Dequeue());
        }
        if (first >= marks.Count - first)
        {
            marks.RemoveRange(0, first);
            first = 0;
        }
        if (work.ReadyCount == ready)
            return;
        entries.Compact();
        work.ScheduleRelease();
    }

    public void Clear()
    {
        first = 0;
        foreach (var mark in marks)
        {
            mark.IsReleased = true;
            mark.Message?.ReleaseLease();
            mark.Message = null;
        }
        marks.Clear();
        marks.TrimExcess();
        entries.Clear();
    }

    public void CompactNewInput() => entries.Compact();

    public void ResumeDispatch(EndpointDispatch owner) => work.ResumeDispatch(owner);
}

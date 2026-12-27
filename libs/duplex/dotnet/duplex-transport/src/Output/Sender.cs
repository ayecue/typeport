#nullable enable
using System;
using System.IO;
using System.Net.Sockets;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Internal.Network;

internal sealed class BatchSender
{
    private enum State
    {
        Idle,
        InFlight,
        Send,
        Pending,
    }

    // A reentrant capacity probe may submit one handshake and queue another using the same bytes.
    private sealed class HandshakeRecord
    {
        public HandshakeRecord(byte[] bytes) => Bytes = bytes;

        public byte[] Bytes { get; }
    }

    private readonly IDriver driver;
    private readonly bool tracked;
    private readonly TransportSession session;
    private readonly Action<ErrorCode, FailureCategory?> disconnect;
    private readonly TransportPublisher? metrics;
    private State state;
    private bool checkingReadiness;
    private ulong sequence;
    private bool earlyCompletion;
    private HandshakeRecord? handshake;
    private Action? requestCapacity;

    public BatchSender(
        IDriver driver,
        WriteCompletion completion,
        TransportSession session,
        Action<ErrorCode, FailureCategory?> disconnect,
        TransportPublisher? metrics
    )
    {
        this.driver = driver;
        tracked = completion == WriteCompletion.Tracked;
        this.session = session;
        this.disconnect = disconnect;
        this.metrics = metrics;
    }

    public bool IsActive { get; private set; }

    // Retain this write for the terminal metrics snapshot until the writer is cleared.
    public bool IsPending => state is State.Send or State.Pending;

    public bool HasPendingOutput => state != State.Idle || handshake != null;

    public void SetCapacityRequest(Action request) => requestCapacity = request;

    public void Start()
    {
        IsActive = true;
        if (
            session.BatchOverhead < 0
            || (driver is IRecordCapacity && session.BatchOverhead == null)
        )
            disconnect(ErrorCode.Insecure, FailureCategory.Security);
    }

    public bool CanSend()
    {
        if (!IsActive || HasPendingOutput || checkingReadiness)
            return false;
        // A custom readiness check can synchronously trigger a handshake or disconnect.
        checkingReadiness = true;
        try
        {
            return session.CanSend() && session.EndReason == null && !HasPendingOutput;
        }
        finally
        {
            checkingReadiness = false;
        }
    }

    public RecordCapacity? GetBatchCapacity()
    {
        if (GetRecordCapacity() is not RecordCapacity capacity)
            return null;
        var overhead = session.BatchOverhead!.Value;
        return new RecordCapacity(capacity.Available - overhead, capacity.Limit - overhead);
    }

    private RecordCapacity? GetRecordCapacity()
    {
        if (driver is not IRecordCapacity capacity)
            return null;
        var priorHandshake = handshake;
        var depth = CallbackScope.Depth;
        try
        {
            return capacity.RecordCapacity;
        }
        catch (Exception error) when (CallbackScope.Depth == depth && IsDriverError(error))
        {
            if (state == State.Idle && handshake == priorHandshake && session.EndReason == null)
                disconnect(ErrorCode.ConnectionLoss, FailureCategory.Write);
            return null;
        }
    }

    public void SendHandshake(byte[] message)
    {
        if (session.EndReason != null)
            return;
        if (handshake != null)
        {
            disconnect(ErrorCode.Insecure, FailureCategory.Security);
            return;
        }
        handshake = new HandshakeRecord(message);
        ResumeWrites();
    }

    public void ResumeWrites()
    {
        // A peer may reply synchronously, before Submit returns or its write completes.
        while (IsActive && state == State.Idle && handshake != null && session.EndReason == null)
        {
            var priorHandshake = handshake;
            var capacity = GetRecordCapacity();
            if (handshake != priorHandshake || session.EndReason != null)
                return;
            if (
                capacity is RecordCapacity limit
                && RequiresWait(priorHandshake.Bytes.Length, limit)
            )
            {
                requestCapacity?.Invoke();
                return;
            }
            handshake = null;
            Submit(priorHandshake.Bytes);
        }
    }

    // The driver rejects a record over its hard limit in Submit.
    public static bool RequiresWait(int bytes, RecordCapacity capacity) =>
        bytes > capacity.Available && bytes <= capacity.Limit;

    public void SendApplication(byte[] batch)
    {
        if (!IsActive || HasPendingOutput || session.EndReason != null)
            return;
        state = State.InFlight;
        try
        {
            var record = Seal(batch);
            if (session.EndReason != null)
                return;
            if (session.BatchOverhead is int overhead && record.Length - batch.Length != overhead)
            {
                disconnect(ErrorCode.Insecure, FailureCategory.Security);
                return;
            }
            Submit(record);
        }
        finally
        {
            if (state == State.InFlight)
                state = State.Idle;
        }
        ResumeWrites();
    }

    private byte[] Seal(byte[] batch)
    {
        using var callback = CallbackScope.Enter();
        try
        {
            return session.Seal(batch)
                ?? throw new InvalidOperationException("The secure session returned no record.");
        }
        catch
        {
            // Egress has committed this batch. Even a nested exception creates a gap in the record stream.
            try
            {
                if (session.EndReason == null)
                    disconnect(ErrorCode.Insecure, FailureCategory.Security);
            }
            catch
            {
                // Preserve the protection failure if a cleanup callback also throws.
            }
            throw;
        }
    }

    public void CompleteWrite(ulong number)
    {
        if (!tracked || session.EndReason != null || number != sequence)
            return;
        if (state == State.Send)
        {
            // A synchronous failure returned by Submit takes precedence.
            earlyCompletion = true;
            return;
        }
        if (state != State.Pending)
            return;
        state = State.Idle;
        metrics?.RecordCompleted();
        ResumeWrites();
    }

    public void Clear()
    {
        state = State.Idle;
        handshake = null;
    }

    private void Submit(byte[] record)
    {
        if (session.EndReason != null)
            return;
        if (tracked)
        {
            if (sequence == ulong.MaxValue)
            {
                disconnect(ErrorCode.ConnectionLoss, null);
                return;
            }
            sequence++;
        }
        earlyCompletion = false;
        state = State.Send;
        try
        {
            metrics?.RecordSubmitted(record.Length);
            if (session.EndReason != null)
                return;
            var result = SubmitToDriver(record);
            if (session.EndReason != null)
                return;
            if (result.Kind == SubmissionKind.Failure)
            {
                disconnect(result.Reason!.Value, result.Failure);
                return;
            }
            if (tracked && !earlyCompletion)
            {
                if (result.Kind == SubmissionKind.Pending)
                {
                    state = State.Pending;
                    return;
                }
                if (result.Kind == SubmissionKind.Complete)
                {
                    state = State.Idle;
                    metrics?.RecordCompleted();
                    return;
                }
            }
            if (tracked || result.Kind != SubmissionKind.Untracked)
                disconnect(ErrorCode.ConnectionLoss, null);
        }
        finally
        {
            if (state == State.Send)
                state = State.Idle;
        }
    }

    private Submission SubmitToDriver(byte[] record)
    {
        var depth = CallbackScope.Depth;
        try
        {
            return driver.Submit(record, sequence);
        }
        catch (Exception error) when (CallbackScope.Depth == depth && IsDriverError(error))
        {
            // Submission may have written part of the record. Retrying could duplicate bytes.
            return Submission.Fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
        }
    }

    private static bool IsDriverError(Exception error) =>
        error is InvalidOperationException or TimeoutException or IOException or SocketException;
}

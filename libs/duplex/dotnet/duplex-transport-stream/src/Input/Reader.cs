#nullable enable
using System;
using System.Threading;
using Typeport.Typecast.Binary.Envelope;
using Typeport.Typecast.Core.Envelope;
using Typeport.Typecast.Stream.Read;

namespace Typeport.Duplex.Internal.IO.Stream;

/// <summary>
/// Reads records on its own thread and posts them to the hub in order, within the limits of its gate. Outside those
/// limits it allocates one read of <see cref="ReadBytes"/> and the record stream's buffer. While a record longer than
/// the gate's limit is copied out of that buffer, both take its length.
/// </summary>
internal sealed class BatchReader
{
    private const int ReadBytes = 64 * 1024;

    private readonly System.IO.Stream stream;
    private readonly Action<FailureCategory?, bool> end;
    private readonly InputGate gate = new();
    private IDriverReceiver? receiver;
    private volatile bool isDiscarding;

    /// <param name="end">Reports the failure, if any, and whether EOF fell between complete records.</param>
    public BatchReader(System.IO.Stream stream, Action<FailureCategory?, bool> end)
    {
        this.stream = stream;
        this.end = end;
    }

    public void Start(IDriverReceiver receiver, string name)
    {
        this.receiver = receiver;
        new Thread(Read) { IsBackground = true, Name = name }.Start();
    }

    public void SetPause(bool value) => gate.SetPause(value);

    /// <summary>Stops reading. The hub still receives the records already posted.</summary>
    public void Close() => gate.Close();

    /// <summary>Stops reading and drops the records already posted.</summary>
    public void Abort()
    {
        isDiscarding = true;
        gate.Close();
    }

    private void Read()
    {
        var records = new RecordStream(LengthEnvelope.Instance);
        var bytes = new byte[ReadBytes];
        FailureCategory? failure = null;
        var isEndOfStream = false;
        try
        {
            while (gate.WaitForSpace(records.UnreadBytes))
            {
                var count = stream.Read(bytes, 0, bytes.Length);
                if (count == 0)
                {
                    isEndOfStream = records.UnreadBytes == 0;
                    if (!isEndOfStream)
                        failure = FailureCategory.Framing;
                    break;
                }
                if (!records.Process(bytes, count, Post, gate))
                    break;
            }
        }
        catch (Exception error)
        {
            // A custom stream can throw any exception. None may escape the reader thread.
            failure = Classify(error);
        }
        end(failure, isEndOfStream);
    }

    /// <summary>Returns null for a disposed stream, which does not reveal who disposed it.</summary>
    private static FailureCategory? Classify(Exception error) =>
        error switch
        {
            StreamException _ => FailureCategory.Framing,
            ObjectDisposedException _ => null,
            _ => FailureCategory.Read,
        };

    private void Post(byte[] record)
    {
        if (!receiver!.Hub.Post(() => Receive(record)))
        {
            gate.Release(record.Length);
            gate.Close();
        }
    }

    private void Receive(byte[] record)
    {
        try
        {
            if (!isDiscarding)
                receiver!.Receive(record);
        }
        finally
        {
            gate.Release(record.Length);
        }
    }
}

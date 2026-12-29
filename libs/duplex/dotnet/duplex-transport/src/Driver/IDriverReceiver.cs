#nullable enable
namespace Typeport.Duplex;

/// <summary>Use the hub owner for direct calls. A driver thread can post a disconnect or clean EOF during shutdown.</summary>
public interface IDriverReceiver
{
    Hub Hub { get; }

    /// <summary>Transfers ownership of the record. Copy borrowed buffers before calling.</summary>
    void Receive(byte[] record);

    /// <summary>Can also be called from a worker. Completion then runs on the hub.</summary>
    void CompleteWrite(ulong sequence);

    void ResumeWrites();

    void Disconnect(ErrorCode reason = ErrorCode.ConnectionLoss, FailureCategory? failure = null);

    bool PostDisconnect(
        ErrorCode reason = ErrorCode.ConnectionLoss,
        FailureCategory? failure = null
    );

    bool PostEndOfStream();
}

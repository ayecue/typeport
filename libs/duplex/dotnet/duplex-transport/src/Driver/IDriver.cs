#nullable enable
using System;

namespace Typeport.Duplex;

/// <summary>
/// One connected resource. Preparation snapshots the declarations. Disposal can occur inside a
/// receiver callback, even during startup or submission. Invoke callbacks outside driver locks.
/// </summary>
public interface IDriver : IDisposable
{
    string Name { get; }

    DriverRoles Roles { get; }

    Capabilities Capabilities { get; }

    WriteCompletion WriteCompletion { get; }

    /// <summary>Install the receiver and enable submission before delivering any input.</summary>
    void Start(IDriverReceiver receiver);

    /// <summary>
    /// Only a pending write requires a later completion. Untracked drivers ignore the sequence.
    /// A refusal is terminal; the transport cannot replay a partially transmitted record.
    /// </summary>
    Submission Submit(byte[] record, ulong sequence);

    /// <summary>Supplies 16 bytes of entropy, including during channel configuration before Start.</summary>
    byte[] GetRandomBytes();
}

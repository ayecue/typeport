#nullable enable
namespace Typeport.Duplex;

public interface IWriteNotifications
{
    /// <summary>
    /// Returns true to promise one <see cref="IDriverReceiver.ResumeWrites"/> on the hub once the outstanding bytes fall, or a
    /// disconnect. Returns false if no write is outstanding. A notification reports capacity, not completion.
    /// </summary>
    bool TryRequestNotification();
}

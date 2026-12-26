#nullable enable
namespace Typeport.Duplex.Client.Strategy;

/// <summary>Implemented by the channel of a client.</summary>
public interface IClientSender
{
    /// <summary>Returns the current connection. A later connection requires another call and new bindings.</summary>
    /// <remarks>Without an active connection the channel throws a ChannelException of kind Unavailable.</remarks>
    ClientSession GetSession();
}

#nullable enable
namespace Typeport.Duplex.Provider.Strategy;

/// <summary>Implemented by the channel of a provider.</summary>
public interface IProviderSender
{
    /// <summary>Returns the current connection. A later connection requires another call and new bindings.</summary>
    /// <remarks>Without an active connection the channel throws a ChannelException of kind Unavailable.</remarks>
    ProviderSession GetSession();
}

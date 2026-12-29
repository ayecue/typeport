#nullable enable
namespace Typeport.Duplex;

public sealed class ClientOptions
{
    public ClientOptions(ChannelOptions? channel = null) =>
        Channel = channel ?? new ChannelOptions();

    public ChannelOptions Channel { get; }

    public static implicit operator ClientOptions?(ChannelOptions? channel) =>
        channel == null ? null : new ClientOptions(channel);
}

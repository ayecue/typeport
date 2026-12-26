#nullable enable
namespace Typeport.Duplex;

public sealed class ProviderOptions
{
    public ProviderOptions(ChannelOptions? channel = null) =>
        Channel = channel ?? new ChannelOptions();

    public ChannelOptions Channel { get; }

    public static implicit operator ProviderOptions?(ChannelOptions? channel) =>
        channel == null ? null : new ProviderOptions(channel);
}

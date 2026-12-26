namespace Typeport.Duplex.TestSupport;

/// <summary>A provider that sends nothing but responses.</summary>
internal sealed class RespondingPeer(ProviderChannel channel) : ScenarioPeer(channel);

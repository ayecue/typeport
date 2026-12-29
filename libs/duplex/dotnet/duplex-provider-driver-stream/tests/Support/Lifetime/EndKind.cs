namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support.Lifetime;

/// <summary>Public, because xunit requires it of a theory's parameters.</summary>
public enum EndKind
{
    Disconnect,
    Abort,
    Dispose,
}

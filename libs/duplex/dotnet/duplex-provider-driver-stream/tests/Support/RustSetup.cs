namespace Typeport.Duplex.Provider.Driver.Stream.Tests.Support;

/// <summary>Shared with the tests of the client driver.</summary>
internal static class RustSetup
{
    /// <summary>Includes the build of the example.</summary>
    internal static readonly TimeSpan WaitLimit = TimeSpan.FromMinutes(5);

    /// <summary>The identities of the Rust examples tcp-user and tcp-provider.</summary>
    internal static readonly byte[] UserIdentity = Enumerable.Repeat((byte)1, 32).ToArray();
    internal static readonly byte[] ProviderIdentity = Enumerable.Repeat((byte)2, 32).ToArray();
}

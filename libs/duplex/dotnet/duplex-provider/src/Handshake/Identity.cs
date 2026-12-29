#nullable enable
namespace Typeport.Duplex.Internal.Provider;

internal static class ConnectionIdentity
{
    private const uint ConnectionMultiplier = 0x93d765dd;
    private const int ConnectionRotation = 15;

    public static uint GetConnectionId(byte[] random)
    {
        uint hash = 0;
        for (var offset = 0; offset + 4 <= random.Length; offset += 4)
        {
            var word = (uint)(
                random[offset]
                | (random[offset + 1] << 8)
                | (random[offset + 2] << 16)
                | (random[offset + 3] << 24)
            );
            hash = unchecked((hash + word) * ConnectionMultiplier);
        }
        var id = (hash << ConnectionRotation) | (hash >> (32 - ConnectionRotation));
        return id == 0 ? 1 : id;
    }
}

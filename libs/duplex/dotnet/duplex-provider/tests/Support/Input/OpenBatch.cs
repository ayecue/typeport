using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.Tests.ProviderSetup;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests;

internal static class OpenBatch
{
    internal static void WriteSlice(
        ref BatchWriter batch,
        uint connection,
        Action<FrameEncoder> write
    )
    {
        var buffer = new BinaryWriter();
        var frames = new FrameEncoder(buffer);
        write(frames);
        batch.WriteSlice(
            SliceKey.CreateFromRoute(
                new SliceRoute(Role.Client, Calculation.Definition.ChannelId, connection)
            ),
            buffer.Buffer,
            0,
            buffer.Size,
            frames.LastFrameStart!.Value
        );
    }

    internal static byte[] EncodeOpen(uint id, bool incompatible = false) =>
        EncodeControl(CreateOpen(id, incompatible));

    internal static Control CreateOpen(uint id, bool incompatible = false)
    {
        var open = FragmentSetup.CreateOpen(Calculation.Definition);
        open.Id = id;
        if (incompatible)
            open.Fingerprint ^= 1;
        return open;
    }
}

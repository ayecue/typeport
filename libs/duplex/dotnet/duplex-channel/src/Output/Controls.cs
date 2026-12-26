#nullable enable
using Typeport.Duplex.Integration;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Internal.Channel;

internal sealed class ControlWriter
{
    private readonly FrameOutput output;

    public ControlWriter(FrameOutput output) => this.output = output;

    public bool TryWrite(ChannelLifecycle lifecycle, Control control, uint connection)
    {
        var generation = lifecycle.Generation;
        var closeReason = lifecycle.CloseReason;
        var minor = lifecycle.GetSession()?.Core.Minor ?? BinaryWriter.NewestMinor;
        var waitsForTurn = control.Kind == FrameKind.Close && closeReason != null;
        if (!output.TryBeginControl(connection, minor, waitsForTurn, out var frame))
            return false;
        using (frame)
        {
            if (
                generation != lifecycle.Generation
                || lifecycle.CloseReason != closeReason
                || (control.Kind != FrameKind.Close && lifecycle.GetEndReason() != null)
            )
                return false;
            frame.Encoder.WriteControl(control);
            frame.Commit();
            return true;
        }
    }
}

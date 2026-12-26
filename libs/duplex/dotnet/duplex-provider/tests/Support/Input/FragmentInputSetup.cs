using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.TestSupport.FragmentSetup;

namespace Typeport.Duplex.Tests;

public abstract class FragmentInputSetup : FragmentTransport
{
    private protected readonly List<string> texts = [];
    private protected readonly CalculatorChannel channel;

    private protected FragmentInputSetup()
    {
        channel = new CalculatorChannel(
            transport,
            new LogHandler(texts.Add),
            new ChannelOptions { WithoutHealthCheck = true }
        );
        hub.RunReadyWork();
    }

    private protected void ReceiveFragments(byte[] frame, int fragmentLength, uint connection)
    {
        for (var start = 0; start < frame.Length; start += fragmentLength)
        {
            var end = Math.Min(start + fragmentLength, frame.Length);
            var batch = EncodeFragment(frame, start, end, connection);
            transport.Receive(batch);
            Array.Fill(batch, byte.MaxValue);
        }
        hub.RunReadyWork();
    }

    private protected static byte[] EncodeLogFrame(string text) =>
        EncodeFrame(encoder =>
            encoder.WriteMessage(
                Log.MessageType.Id,
                null,
                writer => LogCodec.Write(writer, new Log(text))
            )
        );

    private protected static byte[] EncodeFragmentsBeforePing(byte[] frame, uint connection) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Client,
            connection,
            (writer, encoder) =>
            {
                byte[] first = [0, .. frame[..FirstFragmentLength]];
                byte[] last = [FrameLayout.LastPiece, .. frame[FirstFragmentLength..]];
                TestFrames.WriteRawFrame(writer, encoder, (uint)FrameKind.Fragment, first);
                TestFrames.WriteRawFrame(writer, encoder, (uint)FrameKind.Fragment, last);
                encoder.WriteControl(new Control(FrameKind.Ping));
            }
        );
}

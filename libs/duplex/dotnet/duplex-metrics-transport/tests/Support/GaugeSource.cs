using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Diagnostics.Network.Tests.Support;

internal sealed class GaugeSource : IGaugeSource<TransportOccupancy>
{
    public bool? IsSubmissionPending { get; set; }

    public TransportOccupancy ReadGauges(bool isDetailed) =>
        new(1, 2, IsSubmissionPending, true, true, 3, 4);
}

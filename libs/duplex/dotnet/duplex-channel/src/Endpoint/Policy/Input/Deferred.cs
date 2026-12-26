#nullable enable
using Typeport.Duplex.Internal.Channel;

namespace Typeport.Duplex.Integration;

/// <summary>Owned input that can only be resumed on the retirement turn of its original session.</summary>
public sealed class DeferredInput
{
    internal DeferredInput(EndpointPolicy owner, Control control, long generation)
    {
        Owner = owner;
        Control = control;
        Generation = generation;
    }

    internal EndpointPolicy Owner { get; }
    internal Control Control { get; }
    internal long Generation { get; }
    internal bool Consumed { get; set; }
}

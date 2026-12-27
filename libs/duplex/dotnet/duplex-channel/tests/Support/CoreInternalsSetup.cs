using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class CoreInternalsSetup
{
    internal readonly string[] references = CoreReferenceCheck
        .FindReferences(typeof(CoreInternalsTests).Assembly)
        .ToArray();
}

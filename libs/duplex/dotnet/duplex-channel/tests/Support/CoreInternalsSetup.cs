using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public abstract class CoreInternalsSetup
{
    private protected readonly string[] references = CoreInternals
        .FindReferences(typeof(CoreInternalsTests).Assembly)
        .ToArray();
}

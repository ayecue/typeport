using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Provider.Strategy.Tests;

public abstract class CatalogSetup
{
    private protected readonly ProviderCatalog catalog = new(
        TestSupport.Tracking.Provider.Tracking.Definition
    );
    private protected readonly SendSession session = new(1, 1);
}

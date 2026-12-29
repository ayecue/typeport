using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Client.Strategy.Tests;

public abstract class CatalogSetup
{
    private protected readonly ClientCatalog catalog = new(
        TestSupport.Tracking.Client.Tracking.Definition
    );
    private protected readonly SendSession session = new(1, 1);
}

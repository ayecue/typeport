namespace Typeport.Duplex.Tests.Driver;

public abstract class PreparationSetup
{
    private protected readonly Hub hub = new(() => 0);
    private protected readonly StartupDriver driver = new();
}

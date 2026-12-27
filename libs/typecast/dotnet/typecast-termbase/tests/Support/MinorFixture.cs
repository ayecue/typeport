using System.IO;

namespace Typeport.Typecast.Termbase.Tests.Support;

public static class MinorFixture
{
    public static string ReadFixture(int minor) =>
        File.ReadAllText(
            Path.Combine(AppContext.BaseDirectory, "Fixtures", $"Minors.{minor}.termbase")
        );
}

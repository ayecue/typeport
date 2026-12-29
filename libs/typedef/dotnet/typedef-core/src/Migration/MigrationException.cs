#nullable enable

namespace Typeport.Typedef.Core.Migration;

public sealed class MigrationException : System.Exception
{
    public MigrationException(string message)
        : base(message) { }

    public MigrationException(string message, System.Exception innerException)
        : base(message, innerException) { }
}

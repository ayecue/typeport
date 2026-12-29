using Typeport.Duplex.IO.Stream.Tests.Support.Streams;

namespace Typeport.Duplex.IO.Stream.Tests.Support.Lifetime;

public static class FailureSetup
{
    /// <summary>Longer than the runtime needs to end the process for an unhandled exception.</summary>
    internal static readonly TimeSpan SettleTime = TimeSpan.FromMilliseconds(50);

    public static TheoryData<StreamOperation, Type> Failures =>
        new MatrixTheoryData<StreamOperation, Type>(
            Enum.GetValues<StreamOperation>(),
            [
                typeof(IOException),
                typeof(InvalidOperationException),
                typeof(TimeoutException),
                typeof(ApplicationException),
            ]
        );
}

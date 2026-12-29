using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

internal sealed class ReportingDriver : TestDriver, IFailureReports
{
    public override string Name => "reporting";

    public Exception? Failure { get; set; }

    public override Submission Submit(byte[] batch, ulong sequence)
    {
        if (Failure != null)
            throw Failure;
        return Submission.Untracked;
    }
}

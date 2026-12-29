#nullable enable
namespace Typeport.Duplex;

public enum WriteCompletion
{
    Untracked = 1,
    Tracked,
}

public enum SubmissionKind
{
    Complete = 1,
    Pending,
    Untracked,
    Failure,
}

public readonly struct Submission
{
    private Submission(
        SubmissionKind kind,
        ErrorCode? reason = null,
        FailureCategory? failure = null
    )
    {
        Kind = kind;
        Reason = reason;
        Failure = failure;
    }

    public SubmissionKind Kind { get; }

    public ErrorCode? Reason { get; }

    public FailureCategory? Failure { get; }

    public static Submission Complete => new(SubmissionKind.Complete);

    public static Submission Pending => new(SubmissionKind.Pending);

    public static Submission Untracked => new(SubmissionKind.Untracked);

    public static Submission Fail(ErrorCode reason, FailureCategory? failure = null) =>
        new(SubmissionKind.Failure, reason, failure);
}

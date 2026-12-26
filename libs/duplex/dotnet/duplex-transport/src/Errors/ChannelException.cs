#nullable enable
using System;
using System.Linq;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typedef.Core.Validation;

namespace Typeport.Duplex;

public sealed class ChannelException : Exception
{
    private ChannelException(
        ChannelExceptionKind kind,
        ErrorCode code,
        Violation? violation,
        string message
    )
        : base(message)
    {
        Kind = kind;
        Code = code;
        Violation = violation;
    }

    public ChannelExceptionKind Kind { get; }

    public ErrorCode Code { get; }

    public Violation? Violation { get; }

    public bool IsOverload => Kind == ChannelExceptionKind.Rejection && Code == ErrorCode.Overload;

    public static ChannelException CreateRejection(ErrorCode code) =>
        new ChannelException(ChannelExceptionKind.Rejection, code, null, $"rejected as {code}");

    public static ChannelException CreateUnavailable() =>
        new ChannelException(
            ChannelExceptionKind.Unavailable,
            ErrorCode.UnsupportedVersion,
            null,
            "the message isn't part of the protocol version this connection uses"
        );

    public static ChannelException CreateInvalid(Violation violation) =>
        new ChannelException(
            ChannelExceptionKind.Rejection,
            ErrorCode.Invalid,
            violation,
            $"a field breaks its requirement {violation.Requirement}"
        );

    public static Exception ConvertError(Exception error) =>
        error switch
        {
            ValidationException validation => CreateInvalid(
                new Violation(validation.Path.ToArray(), ConvertRequirement(validation.Requirement))
            ),
            EncodeException { Failure: EncodeFailure.Unavailable } => CreateUnavailable(),
            _ => error,
        };

    private static Requirement ConvertRequirement(
        Typedef.Core.Validation.Requirement requirement
    ) =>
        requirement switch
        {
            Typedef.Core.Validation.Requirement.MinLength => Requirement.MinLength,
            Typedef.Core.Validation.Requirement.MaxLength => Requirement.MaxLength,
            Typedef.Core.Validation.Requirement.Minimum => Requirement.Minimum,
            Typedef.Core.Validation.Requirement.Maximum => Requirement.Maximum,
            _ => Requirement.Pattern,
        };

    public static ChannelException CreateChannelEnd(ErrorCode reason) =>
        new ChannelException(
            ChannelExceptionKind.ChannelEnd,
            reason,
            null,
            $"the channel closed as {reason}"
        );
}

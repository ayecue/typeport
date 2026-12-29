#nullable enable
using System;

namespace Typeport.Duplex.Strategy;

/// <summary>
/// A strategy-issued grant instructing the transport how much ordered output to emit from one outbox.
/// Contains no wire offsets or frame layout knowledge.
/// </summary>
public readonly struct OutboxGrant : IEquatable<OutboxGrant>
{
    public OutboxGrant(
        int outbox,
        int byteBudget,
        int fragmentSize,
        int minFragment,
        int? maxFrames = null
    )
    {
        Outbox = outbox;
        ByteBudget = byteBudget;
        FragmentSize = fragmentSize;
        MinFragment = minFragment;
        MaxFrames = maxFrames;
    }

    public int Outbox { get; }

    public int ByteBudget { get; }

    public int FragmentSize { get; }

    public int MinFragment { get; }

    public int? MaxFrames { get; }

    public static OutboxGrant Budget(
        int outbox,
        int byteBudget,
        int fragmentSize,
        int minFragment
    ) => new(outbox, byteBudget, fragmentSize, minFragment, null);

    public static OutboxGrant SingleFrame(int outbox, int fragmentSize) =>
        new(outbox, fragmentSize, fragmentSize, 1, 1);

    public bool Equals(OutboxGrant other) =>
        Outbox == other.Outbox
        && ByteBudget == other.ByteBudget
        && FragmentSize == other.FragmentSize
        && MinFragment == other.MinFragment
        && MaxFrames == other.MaxFrames;

    public override bool Equals(object? obj) => obj is OutboxGrant other && Equals(other);

    public override int GetHashCode() =>
        HashCode.Combine(Outbox, ByteBudget, FragmentSize, MinFragment, MaxFrames);

    public static bool operator ==(OutboxGrant left, OutboxGrant right) => left.Equals(right);

    public static bool operator !=(OutboxGrant left, OutboxGrant right) => !left.Equals(right);
}

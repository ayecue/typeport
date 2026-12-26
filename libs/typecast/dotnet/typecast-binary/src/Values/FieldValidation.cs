#nullable enable
using System.Collections.Generic;
using System.Linq;
using Typeport.Typedef.Core.Validation;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Typecast.Binary.Values;

internal static class FieldValidation
{
    public static void ValidateText(
        List<int>? path,
        string value,
        long min,
        long max,
        Pattern? pattern
    )
    {
        if (pattern == null)
        {
            ValidateLength(path, BinaryWriter.Utf8.GetByteCount(value), min, max);
            return;
        }
        var bytes = BinaryWriter.Utf8.GetBytes(value);
        ValidateLength(path, bytes.Length, min, max);
        ValidateMatch(path, pattern, bytes, 0, bytes.Length);
    }

    public static List<int> Enter(List<int>? path, int position)
    {
        var fieldPath = path ?? new List<int>();
        fieldPath.Add(position);
        return fieldPath;
    }

    public static void Advance(List<int>? path)
    {
        if (path != null && path.Count > 0)
        {
            path[path.Count - 1]++;
        }
    }

    public static ValidationException CreateValidationException(
        List<int>? path,
        Requirement requirement
    ) =>
        new ValidationException(
            requirement,
            path?.Select(position => (uint)position).ToArray() ?? new uint[0]
        );

    public static void ValidateLength(List<int>? path, long length, long min, long max)
    {
        if (length < min)
        {
            throw CreateValidationException(path, Requirement.MinLength);
        }
        if (length > max)
        {
            throw CreateValidationException(path, Requirement.MaxLength);
        }
    }

    public static long ValidateRange(List<int>? path, long value, long min, long max)
    {
        if (value < min)
        {
            throw CreateValidationException(path, Requirement.Minimum);
        }
        if (value > max)
        {
            throw CreateValidationException(path, Requirement.Maximum);
        }
        return value;
    }

    public static ulong ValidateRange(List<int>? path, ulong value, ulong min, ulong max)
    {
        if (value < min)
        {
            throw CreateValidationException(path, Requirement.Minimum);
        }
        if (value > max)
        {
            throw CreateValidationException(path, Requirement.Maximum);
        }
        return value;
    }

    public static double ValidateRange(List<int>? path, double value, double min, double max)
    {
        if (!(value >= min))
        {
            throw CreateValidationException(path, Requirement.Minimum);
        }
        if (value > max)
        {
            throw CreateValidationException(path, Requirement.Maximum);
        }
        return value;
    }

    public static void ValidateMatch(
        List<int>? path,
        Pattern? pattern,
        byte[] bytes,
        int start,
        int end
    )
    {
        if (pattern != null && !pattern.Matches(bytes, start, end))
        {
            throw CreateValidationException(path, Requirement.Pattern);
        }
    }
}

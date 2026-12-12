#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Typedef.Core.Validation;

public enum Requirement : uint
{
    MinLength = 1,
    MaxLength = 2,
    Minimum = 3,
    Maximum = 4,
    Pattern = 5,
}

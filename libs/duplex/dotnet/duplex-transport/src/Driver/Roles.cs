using System;

namespace Typeport.Duplex;

[Flags]
public enum DriverRoles
{
    None = 0,
    Client = 1,
    Provider = 2,
}

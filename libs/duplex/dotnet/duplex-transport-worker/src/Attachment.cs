#nullable enable
using System;

namespace Typeport.Duplex.IO.Worker;

public sealed partial class WorkerAttachment
{
    public WorkerAttachment(DriverRoles role)
    {
        if (role != DriverRoles.Client && role != DriverRoles.Provider)
            throw new ArgumentOutOfRangeException(nameof(role));
        Role = role;
    }

    public DriverRoles Role { get; }

    public DriverRoles Combine(WorkerAttachment? additional)
    {
        if (additional == null)
            return Role;
        if (additional.Role == Role)
            throw new ArgumentException("Duplicate worker role.", nameof(additional));
        return Role | additional.Role;
    }
}

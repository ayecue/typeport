#nullable enable
using System;
using System.Collections.Generic;

namespace Typeport.Duplex.IO.WebSocket;

/// <summary>Permits channels of one local role. Combine two attachments to permit both on one connection.</summary>
public sealed class WebSocketAttachment
{
    public WebSocketAttachment(DriverRoles role)
    {
        if (role != DriverRoles.Client && role != DriverRoles.Provider)
            throw new ArgumentOutOfRangeException(nameof(role), role, "expected a single role");
        Role = role;
    }

    public DriverRoles Role { get; }

    internal static DriverRoles CombineRoles(IEnumerable<WebSocketAttachment> attachments)
    {
        if (attachments == null)
            throw new ArgumentNullException(nameof(attachments));
        var roles = DriverRoles.None;
        foreach (var attachment in attachments)
        {
            if (attachment == null)
                throw new ArgumentException("an attachment is null", nameof(attachments));
            if ((roles & attachment.Role) != 0)
                throw new ArgumentException(
                    $"the role {attachment.Role} is attached twice",
                    nameof(attachments)
                );
            roles |= attachment.Role;
        }
        if (roles == DriverRoles.None)
            throw new ArgumentException("expected at least one role", nameof(attachments));
        return roles;
    }
}

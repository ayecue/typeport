#nullable enable
using System;

namespace Typeport.Duplex.Internal.Network;

internal sealed class DriverProfile
{
    public DriverProfile(IDriver driver)
    {
        Name = driver.Name;
        Roles = driver.Roles;
        Capabilities = driver.Capabilities;
        Completion = driver.WriteCompletion;
        StreamWindow = (driver as IStreamWindow)?.StreamWindow ?? 4096u;
        if (string.IsNullOrWhiteSpace(Name))
            throw new ArgumentException("A driver must declare its flavour.", nameof(driver));
        if (
            Roles == DriverRoles.None
            || (Roles & ~(DriverRoles.Client | DriverRoles.Provider)) != 0
        )
            throw new ArgumentException("Invalid driver roles.", nameof(driver));
        if ((Capabilities & ~Capabilities.Persistent) != 0)
            throw new ArgumentException("Invalid driver capabilities.", nameof(driver));
        if (Completion != WriteCompletion.Tracked && Completion != WriteCompletion.Untracked)
            throw new ArgumentException("Invalid write completion mode.", nameof(driver));
        if (StreamWindow == 0)
            throw new ArgumentException("The stream window must be positive.", nameof(driver));
    }

    public string Name { get; }
    public DriverRoles Roles { get; }
    public Capabilities Capabilities { get; }
    public WriteCompletion Completion { get; }
    public uint StreamWindow { get; }

    public void Validate(Role role, Capabilities requiredCapabilities)
    {
        var permission = role switch
        {
            Role.Client => DriverRoles.Client,
            Role.Provider => DriverRoles.Provider,
            _ => throw new ArgumentOutOfRangeException(nameof(role)),
        };
        if ((Roles & permission) == 0)
            throw new InvalidOperationException($"The driver does not support the {role} role.");
        if ((Capabilities & requiredCapabilities) != requiredCapabilities)
            throw new InvalidOperationException(
                $"The driver does not support {requiredCapabilities}."
            );
    }
}

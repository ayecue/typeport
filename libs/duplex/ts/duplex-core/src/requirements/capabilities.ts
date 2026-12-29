import { Role } from '../definition.generated.js';

export type Capabilities = number;

export const Capabilities = {
  CLIENT: 0b001,
  PROVIDER: 0b010,
  PERSISTENT: 0b100,
  NONE: 0,
  ALL: 0b111,

  supports(capabilities: Capabilities, role: Role, requiredFlags: Capabilities): boolean {
    const requiredCapabilities = (role === Role.Client ? Capabilities.CLIENT : Capabilities.PROVIDER) | requiredFlags;

    return (capabilities & requiredCapabilities) === requiredCapabilities;
  }
} as const;

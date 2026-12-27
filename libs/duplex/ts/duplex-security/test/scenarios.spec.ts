import { describe, expect, it } from 'vitest';

import { Scenario, scenarios } from '@typeport/duplex-test-support/harness/scenario';
import { buildScenarioSecurity } from './support/scenario-security.js';

describe('the shared security scenarios', () => {
  const secureScenarios = scenarios.filter(([, scenario]) => scenario.requires?.includes('security'));

  it('should cover the security scenarios', () => {
    expect(secureScenarios.length).toBeGreaterThan(0);
  });

  it.each(secureScenarios)('should run secure scenario %s', async (_name, scenario) => {
    await Scenario.run(scenario, buildScenarioSecurity);
  });
});

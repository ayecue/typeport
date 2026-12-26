import { describe, expect, it } from 'vitest';

import { Scenario, scenarios } from '../../duplex-channel/test/support/scenario.js';
import { buildScenarioSecurity } from './support/scenario-security.js';

describe('the shared security scenarios', () => {
  const secureScenarios = scenarios.filter(([, scenario]) => scenario.requires?.includes('security'));

  it('should_cover_the_security_scenarios', () => {
    expect(secureScenarios.length).toBeGreaterThan(0);
  });

  it.each(secureScenarios)('should_run_secure_scenario_%s', async (_name, scenario) => {
    await Scenario.run(scenario, buildScenarioSecurity);
  });
});

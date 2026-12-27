import { describe, expect, it } from 'vitest';

import { Scenario, scenarios, validate } from '@typeport/duplex-test-support/harness/scenario';

describe('the shared scenarios', () => {
  const plainScenarios = scenarios.filter(([, scenario]) => !scenario.requires?.includes('security'));

  it('should include a plain scenario', () => {
    expect(plainScenarios.length).toBeGreaterThan(0);
  });

  it.each(scenarios)('should match the schema for %s', (_name, scenario) => {
    const valid = validate(scenario);

    expect(validate.errors ?? []).toEqual([]);
    expect(valid).toBe(true);
  });

  it.each(plainScenarios)('should run plain scenario %s', async (_name, scenario) => {
    await Scenario.run(scenario);
  });
});

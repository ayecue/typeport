import { describe, expect, it } from 'vitest';

import { Scenario, scenarios, validate } from './support/scenario.js';

describe('the shared scenarios', () => {
  const plainScenarios = scenarios.filter(([, scenario]) => !scenario.requires?.includes('security'));

  it('should_include_a_plain_scenario', () => {
    expect(plainScenarios.length).toBeGreaterThan(0);
  });

  it.each(scenarios)('should_match_the_schema_for_%s', (_name, scenario) => {
    const valid = validate(scenario);

    expect(validate.errors ?? []).toEqual([]);
    expect(valid).toBe(true);
  });

  it.each(plainScenarios)('should_run_plain_scenario_%s', async (_name, scenario) => {
    await Scenario.run(scenario);
  });
});

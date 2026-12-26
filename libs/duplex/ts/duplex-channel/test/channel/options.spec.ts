import { describe, expect, it } from 'vitest';

import { ChannelSettings } from '../../src/configuration/settings.js';
import { DEFAULT_HEALTH_CHECK } from '@typeport/duplex-core';
import { DEFAULT_MAX_MESSAGE } from '../../src/configuration/options.js';
import { DEFAULT_STREAM_WINDOW } from '@typeport/duplex-transport';
import { Login } from '../login.provider.generated.js';
import { VALIDATION } from '../support/channel/options.js';

describe('flavours', () => {
  it('should_resolve_the_stream_window_from_options_then_flavour_then_driver', () => {
    const windows = [
      new ChannelSettings({ streamWindow: 8 }, { streamWindow: 64 }, 1024, VALIDATION),
      new ChannelSettings({}, { streamWindow: 64 }, 1024, VALIDATION),
      new ChannelSettings({}, undefined, 1024, VALIDATION)
    ].map((settings) => settings.streamWindow);

    expect(windows).toEqual([8, 64, 1024]);
  });

  it('should_use_the_flavour_timeout', () => {
    const timeouts = [
      new ChannelSettings({}, { timeout: 2000 }, 1024, VALIDATION),
      new ChannelSettings({}, undefined, 1024, VALIDATION)
    ].map((settings) => settings.timeout);

    expect(timeouts).toEqual([2000, undefined]);
  });

  it('should_resolve_the_message_limit_from_options_then_flavour_then_default', () => {
    const most = [
      new ChannelSettings({ maxMessage: 16 }, { maxMessage: 1024 }, 1024, VALIDATION),
      new ChannelSettings({}, { maxMessage: 1024 }, 1024, VALIDATION),
      new ChannelSettings({}, undefined, 1024, VALIDATION)
    ].map((settings) => settings.maxMessage);

    expect(most).toEqual([16, 1024, DEFAULT_MAX_MESSAGE]);
  });

  it('should_prefer_explicit_health_checks_over_flavour_defaults', () => {
    const { flavours } = Login;
    const checks = [
      new ChannelSettings({}, flavours.stdio, DEFAULT_STREAM_WINDOW, VALIDATION),
      new ChannelSettings({}, flavours.port, DEFAULT_STREAM_WINDOW, VALIDATION),
      new ChannelSettings({}, undefined, DEFAULT_STREAM_WINDOW, VALIDATION),
      new ChannelSettings({ healthCheck: false }, flavours.stdio, DEFAULT_STREAM_WINDOW, VALIDATION),
      new ChannelSettings(
        { healthCheck: { interval: 9, unhealthyThreshold: 1, closeThreshold: 2 } },
        flavours.port,
        DEFAULT_STREAM_WINDOW,
        VALIDATION
      )
    ].map((settings) => settings.healthCheck);

    expect(checks).toEqual([
      { ...DEFAULT_HEALTH_CHECK, interval: 1000, closeThreshold: 7 },
      undefined,
      DEFAULT_HEALTH_CHECK,
      undefined,
      { interval: 9, unhealthyThreshold: 1, closeThreshold: 2 }
    ]);
  });
});

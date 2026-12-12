import presets from 'presets/eslint';

// emitter and handle-error follow their own formatting.
export default [{ ignores: ['target/', 'libs/duplex/ts/emitter/', 'libs/duplex/ts/handle-error/'] }, ...presets];

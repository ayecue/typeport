#!/usr/bin/env node
'use strict';

const { spawnSync } = require('node:child_process');
const path = require('node:path');

const PLATFORMS = [
  'darwin-arm64',
  'darwin-x64',
  'linux-x64-gnu',
  'linux-arm64-gnu',
  'linux-x64-musl',
  'linux-arm64-musl',
  'win32-x64',
  'win32-arm64'
];

function getLibcSuffix() {
  if (process.platform !== 'linux') {
    return '';
  }

  const report = typeof process.report?.getReport === 'function' ? process.report.getReport() : undefined;

  return report?.header?.glibcVersionRuntime ? '-gnu' : '-musl';
}

function getBinaryPath(platform) {
  if (process.env.TYPEPORT_BINARY) {
    return process.env.TYPEPORT_BINARY;
  }

  const binary = process.platform === 'win32' ? 'typeport.exe' : 'typeport';

  try {
    return path.join(path.dirname(require.resolve(`@typeport/cli-${platform}/package.json`)), 'bin', binary);
  } catch {
    return undefined;
  }
}

const platform = `${process.platform}-${process.arch}${getLibcSuffix()}`;
const binary = getBinaryPath(platform);

if (!binary) {
  const reason = PLATFORMS.includes(platform)
    ? `the package @typeport/cli-${platform} isn't installed; it is an optional dependency of @typeport/cli, ` +
      'so reinstall without --no-optional or --omit=optional, or install it directly'
    : `there is no typeport binary for ${platform}; the platforms are ${PLATFORMS.join(', ')}`;

  console.error(`@typeport/cli: ${reason}. TYPEPORT_BINARY can name a typeport binary to run instead.`);
  process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });

if (result.error) {
  console.error(`@typeport/cli: ${binary}: ${result.error.message}`);
  process.exit(1);
}

process.exit(result.status ?? 1);

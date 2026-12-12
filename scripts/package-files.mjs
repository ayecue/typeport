import { execFileSync } from 'node:child_process';
import { basename } from 'node:path';

function listTargets(value, fieldPath) {
  if (typeof value === 'string') {
    return [{ fieldPath, target: value }];
  }

  if (Array.isArray(value)) {
    return value.flatMap((item, index) => listTargets(item, `${fieldPath}[${index}]`));
  }

  if (value && typeof value === 'object') {
    return Object.entries(value).flatMap(([key, item]) => listTargets(item, `${fieldPath}[${JSON.stringify(key)}]`));
  }

  return [];
}

function hasTarget(target, files) {
  const path = target.replace(/^\.\//, '');

  if (path.includes('*')) {
    const pattern = new RegExp(`^${path.split('*').map(RegExp.escape).join('.+')}$`);

    return files.some((file) => pattern.test(file));
  }

  if (path.endsWith('/')) {
    return files.some((file) => file.startsWith(path));
  }

  return files.includes(path);
}

// `files` are the package's file paths relative to its root, as `package/` holds them in an npm tarball.
export function listMissingFiles(manifest, files) {
  const targets = [
    ...listTargets(manifest.exports, 'exports'),
    ...listTargets(manifest.main, 'main'),
    ...listTargets(manifest.types, 'types'),
    ...listTargets(manifest.typings, 'typings'),
    ...listTargets(manifest.bin, 'bin')
  ];

  return targets.filter(({ target }) => !hasTarget(target, files));
}

function readTarball(tarball) {
  const files = execFileSync('tar', ['-tzf', tarball], { encoding: 'utf8' })
    .split('\n')
    .filter((entry) => entry.startsWith('package/') && !entry.endsWith('/'))
    .map((entry) => entry.slice('package/'.length));
  const manifest = JSON.parse(execFileSync('tar', ['-xzOf', tarball, 'package/package.json'], { encoding: 'utf8' }));

  return { manifest, files };
}

export function checkTarballs(tarballs) {
  const problems = tarballs.flatMap((tarball) => {
    const { manifest, files } = readTarball(tarball);

    return listMissingFiles(manifest, files).map(
      ({ fieldPath, target }) =>
        `${manifest.name} (${basename(tarball)}): ${fieldPath} names ${target}, which the tarball lacks`
    );
  });

  if (problems.length > 0) {
    throw new Error(`package.json names files its package lacks:\n${problems.join('\n')}`);
  }
}

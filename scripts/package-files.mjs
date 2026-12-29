import { execFileSync } from 'node:child_process';
import { basename } from 'node:path';

function listFileTargets(manifestValue, fieldPath) {
  if (typeof manifestValue === 'string') {
    return [{ fieldPath, target: manifestValue }];
  }

  if (Array.isArray(manifestValue)) {
    return manifestValue.flatMap((nestedValue, index) => listFileTargets(nestedValue, `${fieldPath}[${index}]`));
  }

  if (manifestValue && typeof manifestValue === 'object') {
    return Object.entries(manifestValue).flatMap(([field, nestedValue]) =>
      listFileTargets(nestedValue, `${fieldPath}[${JSON.stringify(field)}]`)
    );
  }

  return [];
}

function hasFileTarget(target, packageFilePaths) {
  const targetPath = target.replace(/^\.\//, '');

  if (targetPath.includes('*')) {
    const pattern = new RegExp(`^${targetPath.split('*').map(RegExp.escape).join('.+')}$`);

    return packageFilePaths.some((filePath) => pattern.test(filePath));
  }

  if (targetPath.endsWith('/')) {
    return packageFilePaths.some((filePath) => filePath.startsWith(targetPath));
  }

  return packageFilePaths.includes(targetPath);
}

export function listAbsentFileTargets(manifest, packageFilePaths) {
  const targets = [
    ...listFileTargets(manifest.exports, 'exports'),
    ...listFileTargets(manifest.main, 'main'),
    ...listFileTargets(manifest.types, 'types'),
    ...listFileTargets(manifest.typings, 'typings'),
    ...listFileTargets(manifest.bin, 'bin')
  ];

  return targets.filter(({ target }) => !hasFileTarget(target, packageFilePaths));
}

function readTarball(tarball) {
  const packageFilePaths = execFileSync('tar', ['-tzf', tarball], { encoding: 'utf8' })
    .split('\n')
    .filter((archivePath) => archivePath.startsWith('package/') && !archivePath.endsWith('/'))
    .map((archivePath) => archivePath.slice('package/'.length));
  const manifest = JSON.parse(execFileSync('tar', ['-xzOf', tarball, 'package/package.json'], { encoding: 'utf8' }));

  return { manifest, packageFilePaths };
}

export function checkTarballs(tarballs) {
  const archives = new Map();
  const diagnostics = tarballs.flatMap((tarball) => {
    const { manifest, packageFilePaths } = readTarball(tarball);
    if (archives.has(manifest.name)) throw new Error(`duplicate archive for ${manifest.name}`);
    archives.set(manifest.name, tarball);

    return listAbsentFileTargets(manifest, packageFilePaths).map(
      ({ fieldPath, target }) =>
        `${manifest.name} (${basename(tarball)}): ${fieldPath} names ${target}, which the tarball lacks`
    );
  });

  if (diagnostics.length > 0) {
    throw new Error(`package.json names files its package lacks:\n${diagnostics.join('\n')}`);
  }
  return archives;
}

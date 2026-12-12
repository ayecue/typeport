// Typeport.Tools contains the typeport binaries and MSBuild targets, not a plugin library.
export const PACKAGES_WITHOUT_SOURCES = ['Typeport.Tools'];

export function listLibrariesWithoutSources(packageIds) {
  return packageIds.filter(
    (packageId) =>
      !packageId.endsWith('.Sources') &&
      !PACKAGES_WITHOUT_SOURCES.includes(packageId) &&
      !packageIds.includes(`${packageId}.Sources`)
  );
}

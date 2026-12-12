// Packages with no library to compile into a plugin: Typeport.Tools has the typeport binaries and MSBuild targets.
export const PACKAGES_WITHOUT_SOURCES = ['Typeport.Tools'];

export function listMissingSourcePackages(ids) {
  return ids.filter(
    (id) => !id.endsWith('.Sources') && !PACKAGES_WITHOUT_SOURCES.includes(id) && !ids.includes(`${id}.Sources`)
  );
}

export enum VersionConflict {
  OlderProvider = 'olderProvider',
  /** Also when the provider no longer supports the client's version. */
  NewerProvider = 'newerProvider',
  /** The provider accepts the client's version but defines it differently, as unreleased builds do. */
  DefinitionDifference = 'definitionDifference'
}

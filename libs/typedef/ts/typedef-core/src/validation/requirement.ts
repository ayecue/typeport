export enum Requirement {
  MinLength = 1,
  MaxLength = 2,
  Minimum = 3,
  Maximum = 4,
  Pattern = 5
}

export const REQUIREMENT_MESSAGES: Readonly<Record<Requirement, string>> = {
  [Requirement.MinLength]: 'fewer bytes, items or entries than required',
  [Requirement.MaxLength]: 'more bytes, items or entries than allowed',
  [Requirement.Minimum]: 'below the minimum',
  [Requirement.Maximum]: 'above the maximum',
  [Requirement.Pattern]: "doesn't match the pattern"
};

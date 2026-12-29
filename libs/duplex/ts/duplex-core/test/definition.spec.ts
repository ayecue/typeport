import { ValueKind, BODY } from '@typeport/typedef-core';
import { describe, expect, it } from 'vitest';

import { ErrorCode, GENERATED_CODE_1_0, Requirement, Role, Violation } from '../src/index.js';

describe('Core protocol definitions', () => {
  it('should export the code generator compatibility marker and roles', () => {
    expect(GENERATED_CODE_1_0).toBe(true);
    expect(Role.Client).toBe(0);
    expect(Role.Provider).toBe(1);
    expect(Role.members.map((member) => [member.name, member.value])).toEqual([
      ['Client', 0],
      ['Provider', 1]
    ]);
  });

  it('should assign distinct codes from 1 to 16 matching member metadata', () => {
    const values = [
      ErrorCode.ClosedChannel,
      ErrorCode.Timeout,
      ErrorCode.VersionMismatch,
      ErrorCode.Busy,
      ErrorCode.ConnectionLoss,
      ErrorCode.Panic,
      ErrorCode.UnhandledMessage,
      ErrorCode.DroppedMessage,
      ErrorCode.HandlerFailure,
      ErrorCode.MalformedMessage,
      ErrorCode.UnsupportedVersion,
      ErrorCode.Denial,
      ErrorCode.Cancellation,
      ErrorCode.Insecure,
      ErrorCode.Overload,
      ErrorCode.Invalid
    ];

    expect(values).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    expect(new Set(values).size).toBe(values.length);
    expect(ErrorCode.members.map((member) => member.value)).toEqual(values);

    for (const member of ErrorCode.members) {
      expect((ErrorCode as unknown as Record<number, string>)[member.value]).toBe(member.name);
    }
  });

  it('should expose requirement kinds and resolve violation field descriptors', () => {
    expect(Requirement.MinLength).toBe(1);
    expect(Requirement.MaxLength).toBe(2);
    expect(Requirement.Minimum).toBe(3);
    expect(Requirement.Maximum).toBe(4);
    expect(Requirement.Pattern).toBe(5);
    expect(Requirement.Limit).toBe(6);

    const violation = new Violation({ path: [0, 2], requirement: Requirement.Pattern });
    const pathField = Violation.fields.find((field) => field.property === 'path');
    const requirementField = Violation.fields.find((field) => field.property === 'requirement');

    expect(violation.path).toEqual([0, 2]);
    expect(violation.requirement).toBe(Requirement.Pattern);
    expect(violation[BODY]).toEqual({ path: [0, 2], requirement: Requirement.Pattern });

    expect(pathField).toBeDefined();
    expect(pathField!.type.kind).toBe(ValueKind.List);
    if (pathField?.type.kind === ValueKind.List) expect(pathField.type.item.kind).toBe(ValueKind.Number);

    expect(requirementField).toBeDefined();
    if (requirementField?.type.kind === ValueKind.Enumeration) {
      expect(requirementField.type.resolve()).toBe(Requirement);
    } else {
      expect.fail('expected an enumeration field descriptor');
    }
  });
});

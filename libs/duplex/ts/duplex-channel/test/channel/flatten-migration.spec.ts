import { describe, expect, it } from 'vitest';
import * as older from '@typeport/duplex-test-support/fixtures/inventory.provider';
import * as newer from '@typeport/duplex-test-support/fixtures/inventory.v2.provider';

import { InventoryMigration } from '../support/inventory.js';

describe('migrations of flattened structs', () => {
  const migration = new InventoryMigration();

  it('should move plain fields into a flattened struct', () => {
    const message = new older.Store({ shelf: 'a1', labels: ['red', 'blue'], sizes: [1, 4294967295] });

    expect(migration.migrateStore(message)).toEqual(
      new newer.Store({ shelf: 'a1', labels: ['red', 'blue'], sizes: [1n, 4294967295n] })
    );
  });

  it('should move fields between flattened structs', () => {
    const message = new older.Move({ shelf: 'a1', labels: ['red'], sizes: [7], reason: 'full' });

    expect(migration.migrateMove(message)).toEqual(
      new newer.Move({ shelf: 'a1', labels: ['red'], sizes: [7n], reason: 'full' })
    );
  });

  it('should apply defaults to added and flattened fields', () => {
    expect(migration.migrateCount(new older.Count({ id: 3 }))).toEqual(
      new newer.Count({ id: 3, title: 'all', owners: ['any'] })
    );
  });

  it('should downgrade a flattened struct and reject an overflow', () => {
    const createReport = (size: bigint) => new newer.Report({ shelf: 'a1', labels: ['red'], sizes: [size], id: 3 });

    expect(migration.migrateReport(createReport(7n))).toEqual(
      new older.Report({ shelf: 'a1', labels: ['red'], sizes: [7], id: 3 })
    );
    expect(() => migration.migrateReport(createReport(2n ** 64n - 1n))).toThrow(RangeError);
  });

  it('should call the manual method of a flattened struct', () => {
    const message = new older.Ship({
      shipment: new older.Shipment({ shelf: 'a1', id: 3, weights: [1, 2], prices: [5, null], isFragile: true }),
      change: new older.Change.Moved({ shelf: 'b2', id: 4 })
    });

    expect(migration.migrateShip(message)).toEqual(
      new newer.Ship({
        shipment: new newer.Shipment({
          shelf: 'shipped a1',
          region: 'region 3',
          id: 3,
          weights: [1n, 2n],
          prices: [5n, null],
          isFragile: true,
          handling: 'careful'
        }),
        change: new newer.Change.Moved({ shelf: 'moved b2', region: 'region 4', id: 4 })
      })
    );
  });

  it('should preserve absent optional lists', () => {
    const migrateShipment = (lists: { weights?: number[]; prices?: (number | null)[] }) =>
      migration.migrateShip(
        new older.Ship({
          shipment: new older.Shipment({ shelf: 'a1', id: 3, isFragile: false, ...lists }),
          change: new older.Change.Removed()
        })
      ).shipment;

    expect(migrateShipment({ weights: [1] })).toMatchObject({ weights: [1n], prices: undefined });
    expect(migrateShipment({ prices: [5] })).toMatchObject({ weights: undefined, prices: [5n] });
  });

  it('should map both bool values', () => {
    const migrateShipment = (isFragile: boolean) =>
      migration.migrateShip(
        new older.Ship({
          shipment: new older.Shipment({ shelf: 'a1', id: 3, isFragile }),
          change: new older.Change.Removed()
        })
      ).shipment;

    expect(migrateShipment(true)).toMatchObject({ isFragile: true, handling: 'careful' });
    expect(migrateShipment(false)).toMatchObject({ isFragile: false, handling: 'normal' });
  });

  it('should call the manual method of a flattened struct on downgrade', () => {
    const message = new newer.Return({ parcel: new newer.Parcel({ shelf: 'a1', id: 3 }) });

    expect(migration.migrateReturn(message)).toEqual(
      new older.Return({
        parcel: new older.Parcel({ shelf: 'returned a1', labels: ['parcel'], sizes: [3], id: 3 })
      })
    );
  });
});

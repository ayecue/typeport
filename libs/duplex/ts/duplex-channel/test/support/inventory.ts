import * as older from '@typeport/duplex-test-support/fixtures/inventory.provider';
import * as newer from '@typeport/duplex-test-support/fixtures/inventory.v2.provider';
import { InventoryMigration1 } from '@typeport/duplex-test-support/fixtures/inventory.provider.migration';

export class InventoryMigration extends InventoryMigration1 {
  upChangeMovedOrigin(value: older.Change.Moved): newer.Origin {
    return new newer.Origin({ shelf: `moved ${value.shelf}`, region: `region ${value.id}` });
  }

  upShipmentOrigin(value: older.Shipment): newer.Origin {
    return new newer.Origin({ shelf: `shipped ${value.shelf}`, region: `region ${value.id}` });
  }

  downParcelPlace(value: newer.Parcel): older.Place {
    return new older.Place({ shelf: `returned ${value.shelf}`, labels: ['parcel'], sizes: [value.id] });
  }
}

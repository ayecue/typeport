using InventoryV1 = Typeport.Duplex.TestSupport.Inventory.Provider;
using InventoryV2 = Typeport.Duplex.TestSupport.Inventory.V2.Provider;

namespace Typeport.Duplex.Tests;

internal sealed class InventoryMigration : InventoryV2.InventoryMigration1
{
    public static InventoryV2.Report CreateReport(ulong size) =>
        new(shelf: "a1", labels: ["red"], sizes: [size], id: 3);

    public override InventoryV2.Origin UpChangeMovedOrigin(InventoryV1.Change.Moved value) =>
        new(shelf: $"moved {value.Shelf}", region: $"region {value.Id}");

    public override InventoryV2.Origin UpShipmentOrigin(InventoryV1.Shipment value) =>
        new(shelf: $"shipped {value.Shelf}", region: $"region {value.Id}");

    public override InventoryV1.Place DownParcelPlace(InventoryV2.Parcel value) =>
        new(shelf: $"returned {value.Shelf}", labels: ["parcel"], sizes: [value.Id]);
}

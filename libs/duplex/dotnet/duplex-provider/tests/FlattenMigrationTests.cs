using Typeport.Typedef.Core.Migration;
using InventoryV1 = Typeport.Duplex.TestSupport.Inventory.Provider;
using InventoryV2 = Typeport.Duplex.TestSupport.Inventory.V2.Provider;

namespace Typeport.Duplex.Tests;

public class FlattenMigrationTests
{
    [Fact]
    public void should_move_plain_fields_into_a_flattened_struct()
    {
        var store = new InventoryMigration().MigrateStore(
            new InventoryV1.Store("a1", ["red", "blue"], [1, uint.MaxValue])
        );

        Assert.Equal("a1", store.Shelf);
        Assert.Equal(["red", "blue"], store.Labels);
        Assert.Equal([1UL, uint.MaxValue], store.Sizes);
    }

    [Fact]
    public void should_move_fields_between_flattened_structs()
    {
        var move = new InventoryMigration().MigrateMove(
            new InventoryV1.Move(shelf: "a1", labels: ["red"], sizes: [7], reason: "full")
        );

        Assert.Equal("a1", move.Shelf);
        Assert.Equal(["red"], move.Labels);
        Assert.Equal([7UL], move.Sizes);
        Assert.Equal("full", move.Reason);
    }

    [Fact]
    public void should_apply_defaults_to_added_and_flattened_fields()
    {
        var count = new InventoryMigration().MigrateCount(new InventoryV1.Count(3));

        Assert.Equal(3U, count.Id);
        Assert.Equal("all", count.Title);
        Assert.Null(count.Note);
        Assert.Equal(["any"], count.Owners);
        Assert.Null(count.Tag);
    }

    [Fact]
    public void should_downgrade_a_flattened_struct_and_reject_an_overflow()
    {
        var report = new InventoryMigration().MigrateReport(InventoryMigration.CreateReport(7));

        Assert.Equal("a1", report.Shelf);
        Assert.Equal(["red"], report.Labels);
        Assert.Equal([7U], report.Sizes);
        Assert.Equal(3U, report.Id);
        Assert.Throws<MigrationException>(() =>
            new InventoryMigration().MigrateReport(InventoryMigration.CreateReport(ulong.MaxValue))
        );
    }

    [Fact]
    public void should_call_the_manual_method_of_a_flattened_struct()
    {
        var ship = new InventoryMigration().MigrateShip(
            new InventoryV1.Ship(
                new InventoryV1.Shipment(
                    shelf: "a1",
                    id: 3,
                    weights: [1, 2],
                    prices: [5, null],
                    isFragile: true
                ),
                new InventoryV1.Change.Moved(shelf: "b2", id: 4)
            )
        );

        Assert.Equal("shipped a1", ship.Shipment.Shelf);
        Assert.Equal("region 3", ship.Shipment.Region);
        Assert.Equal(3U, ship.Shipment.Id);
        Assert.Equal([1UL, 2UL], ship.Shipment.Weights!);
        Assert.Equal([5UL, null], ship.Shipment.Prices!);

        var moved = Assert.IsType<InventoryV2.Change.Moved>(ship.Change);

        Assert.Equal("moved b2", moved.Shelf);
        Assert.Equal("region 4", moved.Region);
        Assert.Equal(4U, moved.Id);
    }

    [Fact]
    public void should_preserve_absent_optional_lists()
    {
        var shipmentWithWeights = new InventoryMigration().UpShipment(
            new InventoryV1.Shipment(
                shelf: "a1",
                id: 3,
                weights: [1],
                prices: null,
                isFragile: false
            )
        );
        var shipmentWithPrices = new InventoryMigration().UpShipment(
            new InventoryV1.Shipment(
                shelf: "a1",
                id: 3,
                weights: null,
                prices: [5],
                isFragile: false
            )
        );

        Assert.Equal([1UL], shipmentWithWeights.Weights!);
        Assert.Null(shipmentWithWeights.Prices);
        Assert.Null(shipmentWithPrices.Weights);
        Assert.Equal([5UL], shipmentWithPrices.Prices!);
    }

    [Theory]
    [InlineData(true, "careful")]
    [InlineData(false, "normal")]
    public void should_map_both_bool_values(bool isFragile, string handling)
    {
        var shipment = new InventoryMigration().UpShipment(
            new InventoryV1.Shipment(
                shelf: "a1",
                id: 3,
                weights: null,
                prices: null,
                isFragile: isFragile
            )
        );

        Assert.Equal(isFragile, shipment.IsFragile);
        Assert.Equal(handling, shipment.Handling);
    }

    [Fact]
    public void should_call_the_manual_method_of_a_flattened_struct_on_downgrade()
    {
        var parcel = new InventoryMigration()
            .MigrateReturn(new InventoryV2.Return(new InventoryV2.Parcel(shelf: "a1", id: 3)))
            .Parcel;

        Assert.Equal("returned a1", parcel.Shelf);
        Assert.Equal(["parcel"], parcel.Labels);
        Assert.Equal([3U], parcel.Sizes);
        Assert.Equal(3U, parcel.Id);
    }
}

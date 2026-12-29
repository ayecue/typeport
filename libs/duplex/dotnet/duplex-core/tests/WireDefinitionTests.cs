namespace Typeport.Duplex.Tests;

public class WireDefinitionTests
{
    [Fact]
    public void should_describe_roles_and_routes_without_binary_operations()
    {
        var role = RoleMetadata.EnumType.GetMember((uint)Role.Provider);
        var route = (Route)Route.StructType.Create([Role.Provider, 1u, 2u]);

        Assert.Equal(nameof(Role.Provider), role?.Name);
        Assert.Equal(Role.Provider, Route.StructType.Fields[0].Get(route));
        Assert.Equal((1u, 2u), (route.Channel, route.Connection));
        Assert.True(((System.Collections.IList)RoleMetadata.EnumType.Members).IsReadOnly);
        Assert.True(((System.Collections.IList)Route.StructType.Fields).IsReadOnly);
    }

    [Fact]
    public void should_copy_wire_lists_before_exposing_read_only_views()
    {
        ushort[] majors = [1, 2];
        uint[] path = [3, 4];
        var version = new Version(1, 0);
        var refusal = new Refuse(1, 1024, version, version, majors);
        var violation = (Violation)Violation.StructType.Create([path, Requirement.Maximum]);

        majors[0] = 9;
        path[0] = 9;

        Assert.Equal((ushort)1, refusal.Majors[0]);
        Assert.Equal(3u, violation.Path[0]);
        Assert.True(((System.Collections.IList)refusal.Majors).IsReadOnly);
        Assert.True(((System.Collections.IList)violation.Path).IsReadOnly);
    }
}

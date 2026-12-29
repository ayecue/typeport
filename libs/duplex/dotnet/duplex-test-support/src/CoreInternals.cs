using System.Reflection;

namespace Typeport.Duplex.TestSupport;

internal static class CoreReferenceCheck
{
    private const int TypeReferenceTable = 0x01000000;
    private const int MemberReferenceTable = 0x0A000000;

    private static readonly Assembly[] RuntimeAssemblies =
    [
        typeof(ProtocolDefinition).Assembly,
        typeof(Transport).Assembly,
        typeof(DuplexChannel).Assembly,
    ];

    // A reference in generic code only resolves with type arguments. The description omits them.
    private static readonly Type[] GenericContext = Enumerable.Repeat(typeof(object), 16).ToArray();

    /// <summary>Throws unless <paramref name="assembly"/> uses exactly the <paramref name="referenceNames"/> runtime internals.</summary>
    public static void VerifyReferences(
        Assembly assembly,
        IReadOnlyCollection<string> referenceNames
    )
    {
        var references = FindReferences(assembly).ToArray();
        var differences = references
            .Except(referenceNames)
            .Select(name => $"not permitted: {name}")
            .Concat(
                referenceNames.Except(references).Select(name => $"permitted but unused: {name}")
            )
            .ToArray();
        if (differences.Length > 0)
            throw new InvalidOperationException(string.Join("\n", differences));
    }

    /// <summary>
    /// Lists the internal runtime types and members that <paramref name="assembly"/> references, implements or
    /// overrides. Constants are missing, since the compiler replaces them with their values.
    /// </summary>
    public static IEnumerable<string> FindReferences(Assembly assembly) =>
        ResolveTable(assembly.ManifestModule, TypeReferenceTable)
            .Concat(ResolveTable(assembly.ManifestModule, MemberReferenceTable))
            .Concat(assembly.GetTypes().SelectMany(FindInheritedMethods))
            .Where(IsRuntimeMember)
            .Select(ResolveDefinition)
            .Where(member => !IsPublic(member))
            .Select(Describe)
            .Distinct()
            .Order(StringComparer.Ordinal);

    /// <summary>
    /// Throws if <paramref name="assembly"/> references a role assembly or an unapproved runtime type.
    /// </summary>
    public static void VerifyDefinitions(
        Assembly assembly,
        IReadOnlyCollection<string> referenceNames
    )
    {
        var roles = assembly
            .GetReferencedAssemblies()
            .Select(reference => reference.Name!)
            .Where(name => name is "Typeport.Duplex.Client" or "Typeport.Duplex.Provider");
        var types = ResolveTable(assembly.ManifestModule, TypeReferenceTable)
            .Where(IsRuntimeMember)
            .Select(Describe);
        var references = roles.Concat(types).Distinct().Except(referenceNames).ToArray();
        if (references.Length > 0)
            throw new InvalidOperationException(string.Join("\n", references));
    }

    private static IEnumerable<MemberInfo> ResolveTable(Module module, int table)
    {
        for (var row = 1; ; row++)
        {
            MemberInfo? member;
            try
            {
                member = module.ResolveMember(table | row, GenericContext, GenericContext);
            }
            catch (ArgumentOutOfRangeException)
            {
                yield break;
            }
            yield return member!;
        }
    }

    // The metadata has no reference to a method that a type implements or overrides.
    private static IEnumerable<MemberInfo> FindInheritedMethods(Type type) =>
        type.GetInterfaces()
            .SelectMany(contract => contract.GetMethods())
            .Concat(
                type.GetMethods(
                        BindingFlags.Instance
                            | BindingFlags.Public
                            | BindingFlags.NonPublic
                            | BindingFlags.DeclaredOnly
                    )
                    .Select(method => method.GetBaseDefinition())
            );

    private static bool IsRuntimeMember(MemberInfo member) =>
        RuntimeAssemblies.Contains((member as Type ?? member.DeclaringType)!.Assembly);

    private static MemberInfo ResolveDefinition(MemberInfo member) =>
        member.Module.ResolveMember(member.MetadataToken)!;

    // A friend can use a protected internal member without deriving from its type.
    private static bool IsPublic(MemberInfo member) =>
        member switch
        {
            Type type => type.IsVisible,
            MethodBase method => method.DeclaringType!.IsVisible
                && (method.IsPublic || method.IsFamily),
            FieldInfo field => field.DeclaringType!.IsVisible && (field.IsPublic || field.IsFamily),
            _ => false,
        };

    private static string Describe(MemberInfo member) =>
        member is Type type ? type.FullName! : $"{member.DeclaringType!.FullName}: {member}";
}

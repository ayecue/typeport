using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;

const BindingFlags MemberLookupFlags =
    BindingFlags.DeclaredOnly
    | BindingFlags.Public
    | BindingFlags.NonPublic
    | BindingFlags.Instance
    | BindingFlags.Static;

var declarations = new List<string>();
var assemblies = args.Select(Assembly.LoadFrom);
foreach (var type in assemblies.SelectMany(assembly => assembly.GetTypes()).Where(IsApiType))
{
    var bases = type.GetInterfaces()
        .Select(contract => contract.ToString())
        .Order(StringComparer.Ordinal)
        .Prepend($"{type.BaseType}");
    var layout = type.StructLayoutAttribute;
    declarations.Add(
        $"{DescribeHeader(type, type.Attributes)} : {string.Join(", ", bases)}{DescribeGenericParameters(type)}"
            + (layout == null ? "" : $" pack={layout.Pack} size={layout.Size}")
    );

    foreach (var member in type.GetMembers(MemberLookupFlags).Where(IsApiMember))
        declarations.Add($"{type} -> {DescribeMember(member)}");
}
Console.WriteLine(JsonSerializer.Serialize(declarations));

static bool IsApiType(Type type) =>
    type.IsPublic
    || (type.IsNestedPublic || type.IsNestedFamily || type.IsNestedFamORAssem)
        && IsApiType(type.DeclaringType!);

static bool IsApiMember(MemberInfo member) =>
    member switch
    {
        FieldInfo field => field.IsPublic || field.IsFamily || field.IsFamilyOrAssembly,
        MethodBase method => method.IsPublic || method.IsFamily || method.IsFamilyOrAssembly,
        PropertyInfo property => property.GetAccessors(true).Any(IsApiMember),
        EventInfo item => IsApiMember(item.AddMethod!),
        _ => false,
    };

static string DescribeMember(MemberInfo member) =>
    member switch
    {
        FieldInfo field => DescribeHeader(field, field.Attributes)
            + DescribeModifiers(field.GetRequiredCustomModifiers())
            + (field.IsLiteral ? $" = {DescribeConstant(field.GetRawConstantValue())}" : ""),
        MethodInfo method =>
            $"{DescribeHeader(method, method.Attributes)}{DescribeParameters(method.GetParameters().Prepend(method.ReturnParameter))}{DescribeGenericParameters(method)}",
        ConstructorInfo constructor =>
            $"{DescribeHeader(constructor, constructor.Attributes)}{DescribeParameters(constructor.GetParameters())}",
        _ => DescribeHeader(member, member.MemberType),
    };

static string DescribeParameters(IEnumerable<ParameterInfo> parameters) =>
    string.Concat(
        parameters.Select(parameter =>
            $"; {DescribeAttributes(parameter.GetCustomAttributesData())}{parameter.Attributes} {parameter}"
            + DescribeModifiers(parameter.GetRequiredCustomModifiers())
            + (parameter.HasDefaultValue ? $" = {DescribeConstant(parameter.RawDefaultValue)}" : "")
        )
    );

static string DescribeModifiers(Type[] modifiers) =>
    string.Concat(modifiers.Select(modifier => $" {modifier}"));

static string DescribeConstant(object? value) =>
    value switch
    {
        null or string or char => JsonSerializer.Serialize(value),
        _ => Convert.ToString(value, CultureInfo.InvariantCulture)!,
    };

static string DescribeGenericParameters(MemberInfo member)
{
    var arguments = member is MethodInfo method
        ? method.GetGenericArguments()
        : ((Type)member).GetGenericArguments();
    return string.Concat(
        arguments.Select(argument =>
            $" where {DescribeHeader(argument, argument.GenericParameterAttributes)}: "
            + string.Join<Type>(", ", argument.GetGenericParameterConstraints())
        )
    );
}

static string DescribeHeader(MemberInfo member, Enum flags) =>
    $"{DescribeAttributes(member.GetCustomAttributesData())}[{flags}] {member}";

static string DescribeAttributes(IList<CustomAttributeData> attributes) =>
    string.Concat(
        attributes
            .Where(ShouldCompareAttribute)
            .Select(attribute => $"{attribute} ")
            .Order(StringComparer.Ordinal)
    );

static bool ShouldCompareAttribute(CustomAttributeData attribute) =>
    // Async methods and iterators name compiler-generated types that vary by build.
    attribute.AttributeType != typeof(DebuggerStepThroughAttribute)
    && !attribute.AttributeType.IsSubclassOf(typeof(StateMachineAttribute))
    // Only the desktop compiler target adds this redundant marker. Both emit IsByRefLikeAttribute.
    && !(
        attribute.AttributeType == typeof(CompilerFeatureRequiredAttribute)
        && attribute.ConstructorArguments[0].Value is CompilerFeatureRequiredAttribute.RefStructs
    );

using System.Reflection;

namespace Typeport.Duplex.Strategy.Tests;

public sealed class ContractShapeTests
{
    [Fact]
    public void should_declare_strategy_options_as_contravariant()
    {
        var parameters = typeof(IDeliveryStrategy<>).GetGenericArguments();

        var parameter = Assert.Single(parameters);
        Assert.Equal(
            GenericParameterAttributes.Contravariant,
            parameter.GenericParameterAttributes & GenericParameterAttributes.VarianceMask
        );
        Assert.Contains(typeof(IDeliveryStrategy), typeof(IDeliveryStrategy<int>).GetInterfaces());

        var bind = typeof(IDeliveryStrategy<int>).GetMethod("Bind");
        Assert.NotNull(bind);
        Assert.Equal(typeof(int), bind.ReturnType);
        Assert.Equal(
            new[] { typeof(object), typeof(int) },
            bind.GetParameters().Select(item => item.ParameterType)
        );
    }

    [Fact]
    public void should_declare_strategy_lifecycle_signatures()
    {
        Assert.Equal(typeof(bool), typeof(IDeliveryStrategy).GetProperty("IsReady")!.PropertyType);
        Assert.Equal(typeof(long), typeof(IDeliveryStrategy).GetProperty("Deadline")!.PropertyType);
        Assert.Equal(typeof(object), typeof(IDeliveryStrategy).GetMethod("Invalidate")!.ReturnType);

        var advance = typeof(IDeliveryStrategy).GetMethod("Advance")!;
        Assert.Equal(
            new[] { typeof(long), typeof(Action<object>) },
            advance.GetParameters().Select(item => item.ParameterType)
        );
        var select = typeof(IDeliveryStrategy).GetMethod("Select")!;
        Assert.Equal(typeof(Func<object, Selection>), select.GetParameters()[0].ParameterType);
    }

    [Fact]
    public void should_allow_storing_a_submission_without_a_previous_handle()
    {
        var store = typeof(IDeliverySubmission).GetMethod("Store");
        Assert.NotNull(store);
        var parameters = store.GetParameters();

        Assert.Equal(2, parameters.Length);
        Assert.Equal(typeof(Action<object>), parameters[0].ParameterType);
        Assert.False(parameters[0].IsOptional);
        Assert.Equal(typeof(object), parameters[1].ParameterType);
        Assert.True(parameters[1].IsOptional);
        Assert.True(parameters[1].HasDefaultValue);
        Assert.Null(parameters[1].DefaultValue);

        Assert.Equal(typeof(uint), typeof(IDeliverySubmission).GetProperty("Key")!.PropertyType);
        Assert.Equal(typeof(int), typeof(IDeliverySubmission).GetProperty("Bytes")!.PropertyType);
        Assert.Equal(typeof(long), typeof(IDeliverySubmission).GetProperty("Now")!.PropertyType);
        Assert.Equal(
            typeof(Exception),
            typeof(IDeliverySubmission).GetMethod("Reject")!.ReturnType
        );
        Assert.Equal(
            typeof(Exception),
            typeof(IDeliverySubmission)
                .GetMethod(nameof(IDeliverySubmission.CreateUnavailable))!
                .ReturnType
        );
    }

    [Fact]
    public void should_declare_send_policy_variance_and_decision_types()
    {
        var parameter = Assert.Single(typeof(ISendPolicy<>).GetGenericArguments());
        Assert.Equal(
            GenericParameterAttributes.Contravariant,
            parameter.GenericParameterAttributes & GenericParameterAttributes.VarianceMask
        );

        var policy = typeof(ISendPolicy<string>);
        var notification = policy.GetMethod("DescribeNotification")!;
        Assert.Equal(typeof(SendDescription), notification.ReturnType);
        Assert.Equal(
            new[] { typeof(string), typeof(bool) },
            notification.GetParameters().Select(item => item.ParameterType)
        );
        Assert.Equal(typeof(SendDescription), policy.GetMethod("DescribeRequest")!.ReturnType);
        Assert.Equal(typeof(PendingEncoding), policy.GetMethod("SelectPending")!.ReturnType);
        Assert.Equal(typeof(bool), policy.GetMethod("SupportsSnapshot")!.ReturnType);
    }

    [Fact]
    public void should_declare_sender_variance_and_strategy_bind_constraints()
    {
        var senderParameters = typeof(IDeliverySender<,>).GetGenericArguments();
        Assert.Equal(2, senderParameters.Length);
        Assert.All(
            senderParameters,
            item =>
                Assert.Equal(
                    GenericParameterAttributes.Contravariant,
                    item.GenericParameterAttributes & GenericParameterAttributes.VarianceMask
                )
        );

        var bind = typeof(IDeliverySender<string, int>).GetMethod("Bind");
        Assert.NotNull(bind);
        var generic = bind.GetGenericArguments();
        Assert.Equal(2, generic.Length);

        var strategy = generic[0];
        Assert.True(
            (
                strategy.GenericParameterAttributes
                & GenericParameterAttributes.ReferenceTypeConstraint
            ) != 0
        );
        Assert.False(
            (
                strategy.GenericParameterAttributes
                & GenericParameterAttributes.DefaultConstructorConstraint
            ) != 0
        );

        var constraint = Assert.Single(strategy.GetGenericParameterConstraints());
        Assert.True(constraint.IsInterface);
        Assert.True(constraint.IsGenericType);
        Assert.Equal(typeof(IDeliveryStrategy<>), constraint.GetGenericTypeDefinition());
        Assert.Equal(generic[1], constraint.GetGenericArguments()[0]);

        Assert.Equal(
            typeof(DeliveryStatus),
            typeof(IDeliverySender<string, int>).GetMethod("Submit")!.ReturnType
        );
        Assert.Equal(
            typeof(bool),
            typeof(IDeliverySender<string, int>).GetMethod("Invalidate")!.ReturnType
        );
    }

    [Fact]
    public void should_declare_ordered_strategy_and_queue_types()
    {
        var strategy = typeof(IOrderedStrategy);
        Assert.Equal(typeof(int), strategy.GetProperty("TargetBytes")!.PropertyType);
        Assert.Equal(typeof(int), strategy.GetMethod("GetFlushThreshold")!.ReturnType);
        Assert.Equal(
            new[] { typeof(IReadOnlyList<int>), typeof(IOrderedQueues) },
            strategy.GetMethod("Begin")!.GetParameters().Select(item => item.ParameterType)
        );
        Assert.Equal(typeof(bool), strategy.GetMethod("Plan")!.ReturnType);
        Assert.Equal(
            new[] { typeof(IOrderedQueues), typeof(List<OutboxGrant>) },
            strategy.GetMethod("Plan")!.GetParameters().Select(item => item.ParameterType)
        );
        Assert.Equal(
            new[] { typeof(int) },
            strategy.GetMethod("Exclude")!.GetParameters().Select(item => item.ParameterType)
        );
        Assert.Equal(
            new[] { typeof(IOrderedQueues) },
            strategy.GetMethod("Commit")!.GetParameters().Select(item => item.ParameterType)
        );
        Assert.Empty(strategy.GetMethod("Reset")!.GetParameters());

        var queues = typeof(IOrderedQueues);
        Assert.Equal(typeof(int), queues.GetProperty("Count")!.PropertyType);
        Assert.Equal(typeof(bool), queues.GetMethod("HasRuns")!.ReturnType);
        Assert.Equal(typeof(int), queues.GetMethod("GetPendingBytes")!.ReturnType);
        Assert.Equal(typeof(bool), queues.GetMethod("IsFragmenting")!.ReturnType);

        var factory = typeof(IOrderedStrategyFactory);
        Assert.Equal(typeof(IOrderedStrategy), factory.GetMethod("Create")!.ReturnType);
    }
}

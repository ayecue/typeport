#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.ExceptionServices;

namespace Typeport.Duplex.Integration;

/// <summary>Reports callback failures after every sibling has had a turn.</summary>
public struct CallbackFailure
{
    private List<Exception>? errors;

    public void Add(Exception error) => (errors ??= new List<Exception>()).Add(error);

    public void Invoke(Action action)
    {
        try
        {
            action();
        }
        catch (Exception error)
        {
            Add(error);
        }
    }

    public void ThrowOnFailure()
    {
        if (errors == null)
            return;
        if (errors.Count == 1)
            ExceptionDispatchInfo.Capture(errors[0]).Throw();
        throw new AggregateException(errors);
    }
}

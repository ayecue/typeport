namespace Typeport.Duplex.IO.Worker.Tests;

internal static class PortSetup
{
    internal static readonly WorkerAttachment Client = new(DriverRoles.Client);
    internal static readonly WorkerAttachment Provider = new(DriverRoles.Provider);

    internal static Task RunAsync(Receiver receiver, WorkerPort port, WorkerAttachment role)
    {
        var finished = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        Assert.True(
            receiver.Hub.Post(() =>
            {
                var driver = port.Bind(receiver.Hub, role);
                receiver.OnCompletion = sequence =>
                {
                    if (sequence == 256)
                        finished.SetResult();
                    else
                        Assert.Equal(
                            SubmissionKind.Pending,
                            driver
                                .Submit(BitConverter.GetBytes((int)sequence + 1), sequence + 1)
                                .Kind
                        );
                };
                driver.Start(receiver);
                Assert.Equal(
                    SubmissionKind.Pending,
                    driver.Submit(BitConverter.GetBytes(1), 1).Kind
                );
            })
        );
        return finished.Task;
    }
}

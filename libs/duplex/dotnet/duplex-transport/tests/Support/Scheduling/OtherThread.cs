namespace Typeport.Duplex.Tests;

internal static class OtherThread
{
    public static Exception? RunElsewhere(Action action)
    {
        Exception? failure = null;
        var thread = new Thread(() => failure = Record.Exception(action));
        thread.Start();
        thread.Join();
        return failure;
    }
}

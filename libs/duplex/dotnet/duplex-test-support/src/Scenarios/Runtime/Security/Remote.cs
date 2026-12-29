namespace Typeport.Duplex.TestSupport;

/// <summary>The other end of a secure transport, whose batches a script can't state.</summary>
internal sealed class ScenarioRemote(ScenarioOwner owner, ScenarioEndpoint endpoint)
{
    private bool forgesNext;

    public void ForgeNext() => forgesNext = true;

    public void Relay(ScenarioEndpoint local)
    {
        for (; ; )
        {
            owner.RunReadyWork();
            var sentBatches = local.TakeBatches();
            sentBatches.ForEach(endpoint.Transport.Receive);
            owner.RunReadyWork();
            var returnedBatches = endpoint.TakeBatches();
            if (forgesNext && returnedBatches.Count > 0)
            {
                returnedBatches[0][^1] ^= 1;
                forgesNext = false;
            }
            returnedBatches.ForEach(local.Transport.Receive);
            if (sentBatches.Count == 0 && returnedBatches.Count == 0)
            {
                return;
            }
        }
    }
}

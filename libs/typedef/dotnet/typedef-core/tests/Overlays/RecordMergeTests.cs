using Typeport.Typedef.Core.Overlays;

namespace Typeport.Typedef.Core.Tests.Overlays;

public sealed class RecordMergeTests
{
    [Fact]
    public void should_overwrite_matching_keys_and_union_remaining_keys_without_mutating_inputs()
    {
        var original = new Dictionary<string, int> { ["a"] = 1, ["b"] = 2 };
        var changes = new Dictionary<string, int> { ["b"] = 20, ["c"] = 30 };

        var result = RecordMerge.Apply(original, changes);

        Assert.Equal(3, result.Count);
        Assert.Equal(1, result["a"]);
        Assert.Equal(20, result["b"]);
        Assert.Equal(30, result["c"]);

        Assert.Equal(2, original.Count);
        Assert.Equal(2, original["b"]);
        Assert.Equal(2, changes.Count);

        var mutable = Assert.IsAssignableFrom<IDictionary<string, int>>(result);
        mutable["a"] = 99;
        mutable.Remove("c");

        Assert.Equal(1, original["a"]);
        Assert.True(original.ContainsKey("a"));
        Assert.False(original.ContainsKey("c"));
        Assert.Equal(20, changes["b"]);
        Assert.Equal(30, changes["c"]);
    }

    [Fact]
    public void should_be_idempotent_for_repeated_application_of_same_changes()
    {
        var original = new Dictionary<string, int> { ["a"] = 1, ["b"] = 2 };
        var changes = new Dictionary<string, int> { ["b"] = 5, ["c"] = 6 };

        var once = RecordMerge.Apply(original, changes);
        var twice = RecordMerge.Apply(once, changes);

        Assert.Equal(once.Count, twice.Count);
        foreach (var pair in once)
            Assert.Equal(pair.Value, twice[pair.Key]);
    }

    [Fact]
    public void should_return_independent_copy_when_one_side_is_empty()
    {
        var original = new Dictionary<string, int> { ["a"] = 1 };
        var changes = new Dictionary<string, int> { ["b"] = 2 };
        IReadOnlyDictionary<string, int> empty = new Dictionary<string, int>();

        var copyOfOriginal = RecordMerge.Apply(original, empty);
        var copyOfChanges = RecordMerge.Apply(empty, changes);

        Assert.NotSame(original, copyOfOriginal);
        Assert.NotSame(changes, copyOfChanges);
        Assert.Equal(original["a"], copyOfOriginal["a"]);
        Assert.Equal(changes["b"], copyOfChanges["b"]);
    }

    [Fact]
    public void should_compare_string_keys_case_sensitively_by_default()
    {
        var original = new Dictionary<string, int> { ["Key"] = 1 };
        var changes = new Dictionary<string, int> { ["key"] = 2 };

        var result = RecordMerge.Apply(original, changes);

        Assert.Equal(2, result.Count);
        Assert.Equal(1, result["Key"]);
        Assert.Equal(2, result["key"]);
    }
}

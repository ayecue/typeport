using System.Text.Json.Nodes;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests;

public class ScenarioExpectationTests
{
    [Fact]
    public void should_accept_what_was_expected()
    {
        var expectation = new ScenarioExpectation(new JsonObject { ["connection"] = 1 });
        expectation.Compare("connection", () => 1u);

        var error = Record.Exception(expectation.Finish);

        Assert.Null(error);
    }

    [Fact]
    public void should_report_each_difference()
    {
        var expectation = new ScenarioExpectation(
            new JsonObject { ["connection"] = null, ["health"] = "healthy" }
        );
        expectation.Compare("connection", () => 1u);
        expectation.Compare("health", () => "unhealthy");

        var error = Assert.Throws<InvalidOperationException>(expectation.Finish);

        Assert.Equal(
            "connection 1, expected null\nhealth \"unhealthy\", expected \"healthy\"",
            error.Message
        );
    }

    [Fact]
    public void should_report_an_expectation_nothing_compares()
    {
        var expectation = new ScenarioExpectation(new JsonObject { ["novelty"] = null });

        var error = Assert.Throws<InvalidOperationException>(expectation.Finish);

        Assert.Equal("the C# runner expects no novelty", error.Message);
    }

    [Fact]
    public void should_refuse_a_setting_it_does_not_support()
    {
        var file = new JsonObject { ["peer"] = "client", ["novelty"] = true };

        var error = Assert.Throws<NotSupportedException>(() => new ScenarioSettings(file));

        Assert.Equal("the C# runner supports no novelty", error.Message);
    }
}

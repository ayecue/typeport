using System;
using System.IO;
using Typeport.Typecast.Binary.Errors;
using Typeport.Typecast.Termbase.Read;
using Typeport.Typecast.Termbase.Write;
using static Typeport.Typecast.Termbase.Tests.Support.TermbaseCodecFixture;

namespace Typeport.Typecast.Termbase.Tests;

public class TermbaseTest
{
    [Fact]
    public void should_write_integers_as_decimal_numbers()
    {
        var text = Encode(writer =>
        {
            writer.WriteU32(16_384);
            writer.WriteI64(long.MinValue);
            writer.WriteBool(true);
            writer.WriteU64(ulong.MaxValue);
        });

        Assert.Equal("16384,-9223372036854775808,1,18446744073709551615|", text);
        Assert.Equal(
            (16_384u, long.MinValue, true, ulong.MaxValue),
            Decode(
                reader => (reader.ReadU32(), reader.ReadI64(), reader.ReadBool(), reader.ReadU64()),
                text
            )
        );
    }

    [Fact]
    public void should_retain_the_text_of_a_string_after_its_utf16_length()
    {
        const string value = "a;b,|\U0001F600";
        var text = Encode(writer => writer.WriteString(value));

        Assert.Equal("7|" + value, text);
        Assert.Equal(value, Decode(reader => reader.ReadString(), text));
    }

    [Fact]
    public void should_write_unit_lists_as_their_unit_count_and_units()
    {
        var text = Encode(writer => writer.WriteUnits(new ushort[] { 3, 255, 16_383, 16_384 }));

        Assert.Equal("5|" + CreateText(3, 255, 16_383, 0x4000, 1), text);
        Assert.Equal(
            new ushort[] { 3, 255, 16_383, 16_384 },
            Decode(reader => reader.ReadUnitsU16(), text)
        );
    }

    [Fact]
    public void should_read_bytes_packed15_bits_per_unit_low_bits_first()
    {
        var reader = new TermbaseReader("", CreateText(0x1ff, 0));

        Assert.Equal(new byte[] { 0xff, 0x01 }, reader.ReadPackedBytes(2));
        reader.VerifyEnd();
        Assert.Throws<DecodeException>(() =>
            new TermbaseReader("", CreateText(1)).ReadPackedBytes(2)
        );
    }

    [Theory]
    [InlineData("1,256|", "[0] is 256, outside 0 to 255")]
    [InlineData("1,0.5|", "[0] is 0.5, not an integer")]
    [InlineData("1,1e3|", "[0] is \"1e3\", not a number")]
    [InlineData("1,[1|", "[0] is \"[1\", not a number")]
    [InlineData("1, 1|", "[0] is \" 1\", not a number")]
    [InlineData("1,,|", "[0] is \"\", not a number")]
    [InlineData("2,1|", "[1] is missing")]
    [InlineData("1,1,1|", "the numbers continue after the last value")]
    public void should_reject_values_outside_the_grammar_or_the_type(string text, string message)
    {
        var error = Assert.Throws<FieldException>(() =>
            Decode(
                reader =>
                {
                    var count = reader.ReadLength();
                    for (var index = 0; index < count; index++)
                    {
                        reader.EnterItem(index);
                        reader.ReadU8();
                        reader.Exit();
                    }
                    return count;
                },
                text
            )
        );

        Assert.Equal(message, error.Message);
    }

    [Fact]
    public void should_reject_a_string_past_the_strings_or_splitting_a_character()
    {
        Assert.Equal(
            "the next value is 3 characters long, past the end of the strings",
            Assert
                .Throws<FieldException>(() => Decode(reader => reader.ReadString(), "3|ab"))
                .Message
        );
        Assert.Equal(
            "the next value is 1 characters long, which splits a character",
            Assert
                .Throws<FieldException>(() => Decode(reader => reader.ReadString(), "1|\U0001F600"))
                .Message
        );
    }

    [Fact]
    public void should_write_the_shortest_text_that_reads_back_as_the_same_double()
    {
        var values = new[]
        {
            12.5,
            -0.00390625,
            1e-7,
            0.1 + 0.2,
            1e21,
            -0.0,
            65535.99,
            359.994507,
            5e-324,
        };
        var writer = new TermbaseWriter();

        foreach (var value in values)
        {
            writer.WriteF64(value);
        }

        Assert.Equal(
            "12.5,-0.00390625,0.0000001,0.30000000000000004,1000000000000000000000,-0,65535.99,359.994507,0."
                + new string('0', 323)
                + "5",
            writer.Values
        );

        var reader = new TermbaseReader(writer.Values, "");

        foreach (var value in values)
        {
            Assert.Equal(
                BitConverter.DoubleToInt64Bits(value),
                BitConverter.DoubleToInt64Bits(reader.ReadF64())
            );
        }
    }

    [Fact]
    public void should_write_every_double_of_a_range_as_the_rust_text_reads_it_back()
    {
        var random = new Random(7);

        for (var index = 0; index < 100_000; index++)
        {
            var value = (random.NextDouble() - 0.5) * Math.Pow(10, random.Next(-12, 12));
            var text = FloatText.Write(value);

            Assert.True(FloatText.TryParse(text, out var read), text);
            Assert.Equal(
                BitConverter.DoubleToInt64Bits(value),
                BitConverter.DoubleToInt64Bits(read)
            );
        }
    }

    [Fact]
    public void should_refuse_to_write_a_number_that_isnt_finite()
    {
        foreach (
            var value in new[] { double.NaN, double.PositiveInfinity, double.NegativeInfinity }
        )
        {
            Assert.Throws<ArgumentException>(() => new TermbaseWriter().WriteF64(value));
        }
    }

    [Fact]
    public void should_name_the_text_of_a_failing_float()
    {
        var reader = new TermbaseReader("12.5,1e5,1E+400", "");

        Assert.Equal(12.5, reader.ReadF64());
        Assert.Equal(
            "the next value is \"1e5\", not a number",
            Assert.Throws<FieldException>(() => reader.ReadF64()).Message
        );
        Assert.Equal(
            "the next value is 1E+400, outside the finite numbers",
            Assert.Throws<FieldException>(() => reader.ReadF64()).Message
        );
    }

    [Fact]
    public void should_read_the_shared_float_cases()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "Floats.tsv");
        var count = 0;

        foreach (var line in File.ReadAllLines(path))
        {
            if (line.StartsWith("#", StringComparison.Ordinal))
            {
                continue;
            }
            var columns = line.Split('\t');
            var reader = new TermbaseReader(columns[0] + ",0", "");
            string result;
            try
            {
                result = BitConverter.DoubleToInt64Bits(reader.ReadF64()).ToString("x16");
            }
            catch (FieldException error)
            {
                result = error.Message.EndsWith("not a number", StringComparison.Ordinal)
                    ? "number"
                    : "range";
            }

            Assert.True(result == columns[1], $"{columns[0]}: {result}, not {columns[1]}");
            count++;
        }

        Assert.True(count > 50);
    }

    [Fact]
    public void should_write_each_line_ending_character_as_an_escape_and_read_it_back()
    {
        var cases = new[]
        {
            ("\n", "~n"),
            ("\r", "~r"),
            ("\u0007", "~a"),
            ("\u001b", "~e"),
            ("~", "~t"),
        };

        foreach (var (character, escape) in cases)
        {
            var value = "a" + character + "b";
            var text = Encode(writer => writer.WriteString(value));

            Assert.Equal("4|a" + escape + "b", text);
            Assert.Equal(value, Decode(reader => reader.ReadString(), text));
        }
    }

    [Fact]
    public void should_write_units_without_escapes()
    {
        var text = Encode(writer =>
        {
            writer.WriteString("FIRST\nSECOND");
            writer.WriteUnits(new ushort[] { 10, 13, 7, 27, 126 });
        });

        Assert.Equal("13,5|FIRST~nSECOND" + CreateText(10, 13, 7, 27, 126), text);
        var (value, units) = Decode(reader => (reader.ReadString(), reader.ReadUnitsU16()), text);

        Assert.Equal("FIRST\nSECOND", value);
        Assert.Equal(new ushort[] { 10, 13, 7, 27, 126 }, units);
    }

    [Fact]
    public void should_write_and_read_the_shared_string_cases()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "Strings.tsv");
        var count = 0;

        foreach (var line in File.ReadAllLines(path))
        {
            if (line.StartsWith("#", StringComparison.Ordinal))
            {
                continue;
            }
            var columns = line.Split('\t');
            if (columns[0] == "-")
            {
                var error = Assert.Throws<FieldException>(() =>
                    Decode(reader => reader.ReadString(), columns[1])
                );
                Assert.Equal(columns[2], error.Message);
            }
            else
            {
                var value = string.Concat(
                    columns[0]
                        .Split(' ', StringSplitOptions.RemoveEmptyEntries)
                        .Select(scalar => char.ConvertFromUtf32(Convert.ToInt32(scalar, 16)))
                );

                Assert.Equal(columns[1], Encode(writer => writer.WriteString(value)));
                Assert.Equal(value, Decode(reader => reader.ReadString(), columns[1]));
            }
            count++;
        }

        Assert.True(count > 20);
    }
}

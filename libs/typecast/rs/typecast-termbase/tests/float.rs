use typecast_termbase::{Error, TermbaseReader, TermbaseWriter};

use crate::support::float::FloatCase;
use crate::support::values::{decode, encode};

#[test]
fn should_read_the_shared_float_cases() {
    let cases = FloatCase::read_all();

    assert!(cases.len() > 50, "{}", cases.len());

    for case in cases {
        let line = format!("{},0", case.text);
        let result = match TermbaseReader::new(&line, "").read_float() {
            Ok(value) => format!("{:016x}", value.to_bits()),
            Err(error) if error.to_string().ends_with("not a number") => "number".to_owned(),
            Err(_) => "range".to_owned(),
        };

        assert_eq!(result, case.result, "{:?}", case.text);
    }
}

#[test]
fn should_name_the_text_of_a_failing_float() {
    let mut reader = TermbaseReader::new("12.5,1e5,1E+400", "");

    assert_eq!(reader.read_float(), Ok(12.5));
    assert_eq!(
        reader.read_float().map_err(|error| error.to_string()),
        Err("the next value is \"1e5\", not a number".to_owned())
    );
    assert_eq!(
        reader.read_float().map_err(|error| error.to_string()),
        Err("the next value is 1E+400, outside the finite numbers".to_owned())
    );
}

#[test]
fn should_write_the_shortest_text_that_reads_back_as_the_same_double() {
    let values = [
        12.5,
        -0.003_906_25,
        1e-7,
        0.1 + 0.2,
        1e21,
        -0.0,
        65_535.99,
        359.994_507,
        5e-324,
    ];
    let mut writer = TermbaseWriter::new();

    for value in values {
        writer.write_float(value).expect("a finite number");
    }

    // 5e-324, the smallest double, has its digit 324 places after the point.
    let smallest = format!("0.{}5", "0".repeat(323));

    assert_eq!(
        writer.values(),
        format!(
            "12.5,-0.00390625,0.0000001,0.30000000000000004,1000000000000000000000,-0,65535.99,359.994507,{smallest}"
        )
    );

    let mut reader = TermbaseReader::new(writer.values(), "");

    for value in values {
        assert_eq!(reader.read_float().map(f64::to_bits), Ok(value.to_bits()));
    }
}

#[test]
fn should_refuse_to_write_a_number_that_isnt_finite() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            TermbaseWriter::new().write_float(value),
            Err(Error::NonFinite)
        );
    }
}

#[test]
fn should_write_float_fields_as_numbers_and_read_them_back() {
    let scene = crate::support::scene::create_scene();
    let text = encode(&scene);

    assert!(
        text.contains(",2,12.5,90,1,-0.00390625,0.0000001,0.30000000000000004,"),
        "{text}"
    );
    assert_eq!(decode(&text), Ok(scene));
}

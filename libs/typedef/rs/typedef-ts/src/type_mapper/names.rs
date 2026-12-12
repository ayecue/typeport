use typedef_schema::Name;

const LOCAL_PREFIX: &str = "field";

pub trait TsName {
    fn to_property_name(&self) -> String;

    fn to_local_name(&self) -> String;
}

impl TsName for str {
    fn to_property_name(&self) -> String {
        Name::from_snake(self).to_camel()
    }

    fn to_local_name(&self) -> String {
        format!("{LOCAL_PREFIX}{}", Name::from_snake(self).to_pascal())
    }
}

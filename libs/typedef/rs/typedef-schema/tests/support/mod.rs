use typedef_schema::DefinitionError;

pub fn expect_error<T: std::fmt::Debug>(result: Result<T, DefinitionError>) -> String {
    result.expect_err("the schema is invalid").to_string()
}

pub mod fill;
pub mod folders;
pub mod history;
pub mod library;
pub mod migration;
pub mod versions;

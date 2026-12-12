pub mod release;

use reman_es_duplex::Duplex;
use reman_es_schema::Schema;
pub use reman_test_support::Fixture;

pub fn create_fixture() -> Fixture {
    Fixture::with_ecosystems(|builder| builder.ecosystem(Schema).ecosystem(Duplex))
}

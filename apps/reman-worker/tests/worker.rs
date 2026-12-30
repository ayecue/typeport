use reman_worker_manager::WorkerKind;

use crate::support::repository::DefinitionRepository;

#[test]
fn should_serve_the_ecosystems_schema_and_duplex() {
    let repository = DefinitionRepository::start();

    assert_eq!(repository.worker.list_protocols(), ["reman-ecosystem 2.0"]);
    assert_eq!(
        repository.worker.list_names(),
        [(
            WorkerKind::Ecosystem,
            vec!["schema".to_owned(), "duplex".to_owned()]
        )]
    );
}

use std::cell::RefCell;

use reman_worker_test_support::TestWorker;

pub struct DefinitionRepository {
    pub worker: TestWorker,
    files: RefCell<Vec<String>>,
}

impl DefinitionRepository {
    pub fn start() -> Self {
        DefinitionRepository {
            worker: TestWorker::start("reman-typeport", env!("CARGO_BIN_EXE_reman-typeport"))
                .unwrap(),
            files: RefCell::new(Vec::new()),
        }
    }

    pub fn write(&self, path: &str, text: &str) -> &Self {
        let file = self.worker.root().join(path);

        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        self.files.borrow_mut().push(path.to_owned());

        self
    }

    pub fn write_definition(&self, folder: &str, model: &str, text: &str, notes: &str) -> &Self {
        self.write(&format!("{folder}/{model}"), text)
            .write(&format!("{folder}/.history/1.notes"), notes)
    }

    pub fn list_files(&self) -> Vec<String> {
        self.files.borrow().clone()
    }
}

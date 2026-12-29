use std::cell::RefCell;

use reman_worker_test_support::TestWorker;
use typedef_schema_definition::Version;
use typedef_schema_history::{HistoryFolder, VersionRecord};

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
        self.write_history(folder, 1, 0, false);

        self.write(&format!("{folder}/{model}"), text)
            .write(&format!("{folder}/.history/1.notes"), notes)
    }

    pub fn write_history(&self, folder: &str, major: u16, minor: u16, open: bool) -> &Self {
        let mut history = HistoryFolder::load(&self.worker.root().join(folder)).unwrap();

        for number in 0..=minor {
            let version = Version::new(major, number);
            let mut record = VersionRecord::new(version, Vec::new(), None);

            if number < minor || !open {
                record.lock(history.find_previous_hash(version));
            }

            history.write_file(record).unwrap();
        }

        self.files
            .borrow_mut()
            .push(format!("{folder}/.history/{major}.data"));

        self
    }

    pub fn list_files(&self) -> Vec<String> {
        self.files.borrow().clone()
    }
}

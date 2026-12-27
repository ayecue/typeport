use std::collections::VecDeque;

use super::run::{Bundle, Run};

pub trait OrderedFrames {
    type Connection: Copy;

    fn runs(&self) -> &VecDeque<Run<Self::Connection>>;
    fn unsent_start(&self) -> usize;
    fn next_fragment_start(&self) -> Option<usize>;
    fn frame_end(&self, at: usize, end: usize) -> Option<usize>;
    fn fragment_content(&self, at: usize) -> Option<(usize, bool)>;

    fn single_bundle(&self) -> Option<Bundle> {
        let bundle = self.runs().front()?.bundle;

        self.runs()
            .iter()
            .all(|run| run.bundle == bundle)
            .then_some(bundle)
    }
}

#[cfg(test)]
#[path = "tests/frames.rs"]
mod tests;

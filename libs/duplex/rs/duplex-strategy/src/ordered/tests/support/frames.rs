use std::collections::VecDeque;

use crate::{Bundle, OrderedFrames, Run};

pub struct TestFrames {
    runs: VecDeque<Run<u32>>,
}

impl TestFrames {
    pub fn create(bundles: &[Bundle]) -> Self {
        Self {
            runs: bundles
                .iter()
                .enumerate()
                .map(|(index, &bundle)| Run {
                    connection: None,
                    bundle,
                    end: index + 1,
                    last: index,
                })
                .collect(),
        }
    }
}

impl OrderedFrames for TestFrames {
    type Connection = u32;

    fn runs(&self) -> &VecDeque<Run<Self::Connection>> {
        &self.runs
    }

    fn unsent_start(&self) -> usize {
        0
    }

    fn next_fragment_start(&self) -> Option<usize> {
        None
    }

    fn frame_end(&self, _at: usize, _end: usize) -> Option<usize> {
        None
    }

    fn fragment_content(&self, _at: usize) -> Option<(usize, bool)> {
        None
    }
}

use std::collections::VecDeque;

use duplex_strategy::{Bundle, OrderedFrames, Run};

struct Span {
    start: usize,
    end: usize,
}

pub struct FrameStore {
    spans: Vec<Span>,
    runs: VecDeque<Run<()>>,
    unsent_start: usize,
    next_fragment_start: Option<usize>,
    fragments_enabled: bool,
    header: usize,
}

impl FrameStore {
    pub fn with_runs(runs: &[(Bundle, &[usize])]) -> Self {
        let mut spans = Vec::new();
        let mut deque = VecDeque::new();
        let mut offset = 0_usize;

        for (bundle, lengths) in runs {
            if lengths.is_empty() {
                continue;
            }

            let mut last = offset;

            for length in *lengths {
                last = offset;
                offset += length;
                spans.push(Span {
                    start: last,
                    end: offset,
                });
            }

            deque.push_back(Run {
                connection: None,
                bundle: *bundle,
                end: offset,
                last,
            });
        }

        Self {
            spans,
            runs: deque,
            unsent_start: 0,
            next_fragment_start: None,
            fragments_enabled: true,
            header: 0,
        }
    }

    pub fn without_fragments(lengths: &[usize]) -> Self {
        Self {
            fragments_enabled: false,
            ..Self::with_runs(&[(Bundle::Common, lengths)])
        }
    }

    pub fn with_header(mut self, header: usize) -> Self {
        self.header = header;

        self
    }

    pub fn with_unsent_start(mut self, unsent_start: usize) -> Self {
        self.unsent_start = unsent_start;

        self
    }

    pub fn with_next_fragment_start(mut self, next_fragment_start: usize) -> Self {
        self.next_fragment_start = Some(next_fragment_start);

        self
    }
}

impl OrderedFrames for FrameStore {
    type Connection = ();

    fn runs(&self) -> &VecDeque<Run<Self::Connection>> {
        &self.runs
    }

    fn unsent_start(&self) -> usize {
        self.unsent_start
    }

    fn next_fragment_start(&self) -> Option<usize> {
        self.next_fragment_start
    }

    fn frame_end(&self, at: usize, end: usize) -> Option<usize> {
        self.spans
            .iter()
            .find(|span| span.end > at)
            .map(|span| span.end.min(end))
            .filter(|frame_end| *frame_end > at)
    }

    fn fragment_content(&self, at: usize) -> Option<(usize, bool)> {
        if !self.fragments_enabled {
            return None;
        }

        self.spans
            .iter()
            .find(|span| span.start == at || (span.start < at && at < span.end))
            .map(|span| {
                if at == span.start {
                    (span.start + self.header, true)
                } else {
                    (at, true)
                }
            })
    }
}

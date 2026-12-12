#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    Up,
    Down,
}

impl Direction {
    #[must_use]
    pub fn reverse(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }

    #[must_use]
    pub fn is_from_newer(self) -> bool {
        self == Self::Down
    }

    #[must_use]
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rewrite<T> {
    pub direction: Direction,
    pub from: T,
    pub to: T,
    pub automatic: bool,
}

impl<T> Rewrite<T> {
    pub fn new(direction: Direction, older: T, newer: T, automatic: bool) -> Self {
        let (from, to) = if direction.is_from_newer() {
            (newer, older)
        } else {
            (older, newer)
        };

        Self {
            direction,
            from,
            to,
            automatic,
        }
    }
}

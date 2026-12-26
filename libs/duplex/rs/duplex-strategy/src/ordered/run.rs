#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Bundle {
    #[default]
    Common,
    Key(u32),
}

pub struct Run<C> {
    pub connection: Option<C>,
    pub bundle: Bundle,
    pub end: usize,
    pub last: usize,
}

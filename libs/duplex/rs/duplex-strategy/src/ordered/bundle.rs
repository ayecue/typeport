#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Bundle {
    #[default]
    Common,
    Key(u32),
}

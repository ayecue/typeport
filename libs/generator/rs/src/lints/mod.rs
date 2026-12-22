mod allowances;
mod lifetimes;
mod literals;

use syn::File;
use syn::visit_mut::VisitMut;

use self::allowances::AllowanceSet;
use self::lifetimes::LifetimeElision;
use self::literals::DigitSeparator;

/// Makes generated code pass `clippy::pedantic`, so a crate needs no allowances for it: it rewrites what Clippy requires
/// for, and allows on the item what a schema's own numbers and names raise.
pub(crate) struct ClippyLintSet;

impl ClippyLintSet {
    pub(crate) fn satisfy(file: &mut File) {
        LifetimeElision.visit_file_mut(file);
        DigitSeparator.visit_file_mut(file);
        AllowanceSet::default().visit_file_mut(file);
    }
}

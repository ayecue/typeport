use std::cell::RefCell;
use std::rc::Rc;

use super::HandlerError;

pub(super) type Outcome<T, F> = Result<Result<T, F>, HandlerError>;
/// The dispatcher's completion check and the response task share ownership of the responder.
pub(super) type ResponderSlot<R> = Rc<RefCell<Option<R>>>;

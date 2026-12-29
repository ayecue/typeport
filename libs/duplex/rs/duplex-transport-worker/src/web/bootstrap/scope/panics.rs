use std::cell::RefCell;
use std::panic;

use duplex_core::ErrorCode;
use duplex_transport::{Driver, WeakTransport};

trait PanicTarget {
    fn is_alive(&self) -> bool;
    fn close(&self);
}

impl<D: Driver> PanicTarget for WeakTransport<D> {
    fn is_alive(&self) -> bool {
        self.upgrade()
            .is_some_and(|transport| transport.end_reason().is_none())
    }

    fn close(&self) {
        if let Some(transport) = self.upgrade() {
            transport.close_all(ErrorCode::Panic);
        }
    }
}

thread_local! {
    static TARGETS: RefCell<Vec<Box<dyn PanicTarget>>> = const { RefCell::new(Vec::new()) };
}

pub(in crate::web::bootstrap) struct PanicRegistry;

impl PanicRegistry {
    pub(in crate::web::bootstrap) fn register<D: Driver>(transport: WeakTransport<D>) {
        TARGETS.with_borrow_mut(|targets| {
            targets.retain(|target| target.is_alive());
            targets.push(Box::new(transport));
        });
    }

    pub(in crate::web::bootstrap) fn install_hook() {
        let previous_hook = panic::take_hook();

        panic::set_hook(Box::new(move |info| {
            previous_hook(info);
            web_sys::console::error_1(&info.to_string().into());

            let _ = TARGETS.try_with(|targets| {
                let Ok(targets) = targets.try_borrow() else {
                    return;
                };

                for target in targets.iter() {
                    target.close();
                }
            });
        }));
    }
}

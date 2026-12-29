use std::any::Any;

use duplex_strategy::{BindingId, Bundle, DeliveryError, Strategy};

use super::DeliveryRegistry;
use crate::frame::Route;
use crate::output::delivery::storage::Binding;
use crate::output::ordered::MAX_BUFFERED_BYTES;

impl DeliveryRegistry {
    pub(in crate::output::delivery) fn bind_prepare<S: Strategy>(
        &mut self,
        route: Route,
        message: u32,
        bundle: Bundle,
        options: S::Options,
    ) -> Result<Binding, DeliveryError> {
        if self.bindings.contains_key(&(route, message)) {
            return Err(DeliveryError::Unavailable);
        }

        let (owner, strategy) = self
            .strategies
            .iter_mut()
            .enumerate()
            .find_map(|(i, s)| {
                (s.as_mut() as &mut dyn Any)
                    .downcast_mut::<S>()
                    .map(|s| (i, s))
            })
            .ok_or(DeliveryError::Unavailable)?;
        let id = BindingId::allocate()?;
        let limit = strategy.bind(id, options)?;

        if limit == 0 || limit > MAX_BUFFERED_BYTES {
            strategy.release(id);

            return Err(DeliveryError::Unavailable);
        }

        Ok(Binding {
            id,
            owner,
            bundle,
            limit,
        })
    }

    pub(in crate::output::delivery) fn bind_commit(
        &mut self,
        route: Route,
        message: u32,
        binding: Binding,
    ) {
        self.bindings.insert((route, message), binding);
    }

    pub(in crate::output::delivery) fn release_binding(&mut self, owner: usize, id: BindingId) {
        self.strategies[owner].release(id);
    }

    pub(in crate::output::delivery) fn binding(
        &self,
        route: Route,
        message: u32,
    ) -> Option<(BindingId, usize)> {
        self.bindings
            .get(&(route, message))
            .map(|b| (b.id, b.limit))
    }

    pub(in crate::output::delivery) fn release(&mut self, route: Route) {
        self.storage.release_route(route);
        self.bindings.retain(|&(r, _), b| {
            if route != r {
                return true;
            }

            self.advances[b.owner] = None;
            self.strategies[b.owner].release(b.id);

            false
        });
    }

    pub(in crate::output::delivery) fn release_all(&mut self) {
        self.storage.clear();
        for (_, binding) in self.bindings.drain() {
            self.strategies[binding.owner].release(binding.id);
        }
    }
}

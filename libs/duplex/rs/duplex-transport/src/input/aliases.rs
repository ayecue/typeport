use crate::frame::{Route, SliceKey};

const MAX_ALIAS_KEY: u32 = (1 << 14) - 1;
const MAX_ALIASES: u32 = MAX_ALIAS_KEY / 2;

#[derive(Default)]
pub struct RemoteAliasTable {
    routes: Vec<Option<Route>>,
}

impl RemoteAliasTable {
    pub fn route(&mut self, key: SliceKey) -> Option<Route> {
        match key {
            SliceKey::NoAlias(route) => Some(route),
            SliceKey::Announcement(alias, route) => {
                if alias <= MAX_ALIASES {
                    let index = alias as usize;

                    if index >= self.routes.len() {
                        self.routes.resize(index + 1, None);
                    }

                    self.routes[index] = Some(route);
                }

                Some(route)
            }
            SliceKey::Alias(alias) => self.routes.get(alias as usize).copied().flatten(),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.routes.clear();
    }
}

pub(super) struct Counter;

impl Counter {
    pub(super) fn add(value: &mut u64, amount: u64, saturated: &mut bool) {
        *value = value.saturating_add(amount);
        *saturated |= *value == u64::MAX;
    }
}

#[cfg(test)]
#[path = "tests/counter.rs"]
mod tests;

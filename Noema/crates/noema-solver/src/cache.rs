use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};
/// Process-local content-addressed cache. Computing outside the lock allows
/// independent phrases to solve concurrently and duplicate solves are pure.
pub type Cache<V> = LazyLock<Mutex<BTreeMap<[u8; 32], V>>>;
pub fn cache<V>() -> Mutex<BTreeMap<[u8; 32], V>> {
    Mutex::new(BTreeMap::new())
}
pub fn get<V: Clone>(cache: &Cache<V>, key: &[u8; 32]) -> Option<V> {
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(key)
        .cloned()
}
pub fn insert<V>(cache: &Cache<V>, key: [u8; 32], value: V) {
    let mut m = cache.lock().unwrap_or_else(|e| e.into_inner());
    if m.len() >= 192 {
        m.pop_first();
    }
    m.insert(key, value);
}

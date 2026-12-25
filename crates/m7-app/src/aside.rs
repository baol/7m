//! Work done beside the frame: on threads, or, in a browser, which has none, in its turn on
//! the one there is.

/// Runs `job` beside the game.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn(job: impl FnOnce() + Send + 'static) {
    std::thread::spawn(job);
}

#[cfg(target_arch = "wasm32")]
pub fn spawn(job: impl FnOnce() + Send + 'static) {
    wasm_bindgen_futures::spawn_local(async move { job() });
}

/// `jobs` done side by side, at most eight at once, in their order.
#[cfg(not(target_arch = "wasm32"))]
pub fn side_by_side<T: Sync, R: Send>(jobs: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut out = Vec::with_capacity(jobs.len());
    for batch in jobs.chunks(8) {
        std::thread::scope(|sc| {
            let asks: Vec<_> = batch.iter().map(|j| sc.spawn(|| f(j))).collect();
            out.extend(asks.into_iter().map(|h| h.join().unwrap()));
        });
    }
    out
}

#[cfg(target_arch = "wasm32")]
pub fn side_by_side<T: Sync, R: Send>(jobs: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    jobs.iter().map(f).collect()
}

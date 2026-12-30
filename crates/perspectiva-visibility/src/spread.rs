/// Does the same work on every item, on all processors where there are threads, and gives the
/// results in the order of the items: the drawing never depends on the machine.
#[cfg(not(target_family = "wasm"))]
pub fn spread<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    /// Under this, starting threads costs more than it saves.
    const FEW: usize = 64;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(16));
    if threads < 2 || items.len() < FEW {
        return items.iter().map(work).collect();
    }
    let size = (items.len() / (threads * 16)).max(1);
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            let Some(part) = items.chunks(size).nth(k) else {
                return done;
            };
            done.push((k, part.iter().map(&work).collect::<Vec<R>>()));
        }
    };
    let mut parts = std::thread::scope(|s| {
        // This thread works too, so that all is done even if no other could be started.
        let others: Vec<_> = (1..threads)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(s, run).ok())
            .collect();
        let mut parts = run();
        for o in others {
            match o.join() {
                Ok(p) => parts.extend(p),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
        parts
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}

/// Browsers give this module a single thread.
#[cfg(target_family = "wasm")]
pub fn spread<T, R>(items: &[T], work: impl Fn(&T) -> R) -> Vec<R> {
    items.iter().map(work).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn order_is_kept() {
        for n in [0, 1, 63, 64, 1000, 4097] {
            let items: Vec<usize> = (0..n).collect();
            assert_eq!(
                super::spread(&items, |i| i * i),
                items.iter().map(|i| i * i).collect::<Vec<_>>()
            );
        }
    }
}

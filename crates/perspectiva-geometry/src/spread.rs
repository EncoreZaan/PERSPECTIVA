//! The same work on many things, on all processors where there are threads. Results come in the order
//! of the things: a drawing never depends on the machine it is made on.

/// Things given at once to a processor, at most.
#[cfg(not(target_family = "wasm"))]
const TOGETHER: usize = 32;

/// Does the same work on every item, and gives the results in the order of the items.
#[cfg(not(target_family = "wasm"))]
pub fn spread<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use rayon::prelude::*;
    if items.len() < 2 {
        return items.iter().map(work).collect();
    }
    items.par_iter().map(&work).collect()
}

/// Lets the work on every item add what it finds to a list, and gives the whole in the order of the
/// items. For many small things: a list is made for some of them together, not for each.
#[cfg(not(target_family = "wasm"))]
pub fn gather<T: Sync, R: Send>(items: &[T], work: impl Fn(&T, &mut Vec<R>) + Sync) -> Vec<R> {
    use rayon::prelude::*;
    let some = |part: &[T]| {
        let mut out = Vec::new();
        part.iter().for_each(|i| work(i, &mut out));
        out
    };
    if items.len() < 2 {
        return some(items);
    }
    // Few things may each be long: they are given one by one.
    let together = (items.len() / (rayon::current_num_threads() * 8)).clamp(1, TOGETHER);
    let parts: Vec<Vec<R>> = items.par_chunks(together).map(some).collect();
    let mut all = Vec::with_capacity(parts.iter().map(Vec::len).sum());
    parts.into_iter().for_each(|p| all.extend(p));
    all
}

/// Does two things that do not need each other, at the same time if a processor is free.
#[cfg(not(target_family = "wasm"))]
pub fn both<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    rayon::join(a, b)
}

/// Browsers give this module a single thread.
#[cfg(target_family = "wasm")]
pub fn spread<T, R>(items: &[T], work: impl Fn(&T) -> R) -> Vec<R> {
    items.iter().map(work).collect()
}

#[cfg(target_family = "wasm")]
pub fn gather<T, R>(items: &[T], work: impl Fn(&T, &mut Vec<R>)) -> Vec<R> {
    let mut out = Vec::new();
    items.iter().for_each(|i| work(i, &mut out));
    out
}

#[cfg(target_family = "wasm")]
pub fn both<A, B>(a: impl FnOnce() -> A, b: impl FnOnce() -> B) -> (A, B) {
    (a(), b())
}

#[cfg(test)]
mod tests {
    #[test]
    fn order_is_kept() {
        for n in [0, 1, 31, 32, 33, 1000, 4097] {
            let items: Vec<usize> = (0..n).collect();
            assert_eq!(
                super::spread(&items, |i| i * i),
                items.iter().map(|i| i * i).collect::<Vec<_>>()
            );
            assert_eq!(
                super::gather(&items, |i, out| out.extend(std::iter::repeat_n(*i, i % 3))),
                items
                    .iter()
                    .flat_map(|i| std::iter::repeat_n(*i, i % 3))
                    .collect::<Vec<_>>()
            );
        }
    }
}

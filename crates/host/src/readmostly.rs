//! A reader-writer lock for tables that every game thread reads at each call and that change
//! rarely (the homes of game addresses, the card's buffers by address, descriptor heaps): the
//! standard lock's count of readers is one word every reader writes, so the game's threads,
//! reading at once, took that word's line from each other at every call. Here the readers are
//! spread over stripes, each its own lock on its own line: a reader takes only its thread's
//! stripe; a writer takes every stripe, in order.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

const STRIPES: usize = 16;

#[repr(align(128))]
struct Stripe(RwLock<()>);

pub struct ReadMostly<T> {
    stripes: [Stripe; STRIPES],
    value: UnsafeCell<T>,
}

// The value is reached only through the guards below, which hold the stripes as a RwLock would.
unsafe impl<T: Send> Send for ReadMostly<T> {}
unsafe impl<T: Send + Sync> Sync for ReadMostly<T> {}

/// The calling thread's stripe (threads take them in turn).
fn stripe() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static MINE: usize = NEXT.fetch_add(1, Ordering::Relaxed) % STRIPES;
    }
    MINE.with(|m| *m)
}

pub struct ReadGuard<'a, T> {
    _stripe: RwLockReadGuard<'a, ()>,
    value: &'a T,
}
impl<T> std::ops::Deref for ReadGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value
    }
}

pub struct WriteGuard<'a, T> {
    _stripes: Vec<RwLockWriteGuard<'a, ()>>,
    value: &'a mut T,
}
impl<T> std::ops::Deref for WriteGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value
    }
}
impl<T> std::ops::DerefMut for WriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value
    }
}

impl<T> ReadMostly<T> {
    pub const fn new(value: T) -> Self {
        ReadMostly { stripes: [const { Stripe(RwLock::new(())) }; STRIPES], value: UnsafeCell::new(value) }
    }
    /// Shared access: the calling thread's stripe held. (A panic while a guard was held does not
    /// poison the table: what it guards is changed only whole, by the writer.)
    pub fn read(&self) -> ReadGuard<'_, T> {
        let g = self.stripes[stripe()].0.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: no writer holds every stripe while this one is held for reading.
        ReadGuard { _stripe: g, value: unsafe { &*self.value.get() } }
    }
    /// Sole access: every stripe held, in order.
    pub fn write(&self) -> WriteGuard<'_, T> {
        let gs: Vec<_> = self.stripes.iter().map(|s| s.0.write().unwrap_or_else(|e| e.into_inner())).collect();
        // SAFETY: every stripe is held for writing: no reader and no other writer.
        WriteGuard { _stripes: gs, value: unsafe { &mut *self.value.get() } }
    }
}

impl<T: Default> Default for ReadMostly<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_on_many_threads_see_each_write_whole() {
        static T: ReadMostly<(u64, u64)> = ReadMostly::new((0, 0));
        let readers: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    for _ in 0..20_000 {
                        let g = T.read();
                        assert_eq!(g.0, g.1, "a write seen half made");
                    }
                })
            })
            .collect();
        for i in 1..=2_000 {
            let mut w = T.write();
            w.0 = i;
            w.1 = i;
        }
        for r in readers {
            r.join().unwrap();
        }
        assert_eq!(*T.read(), (2_000, 2_000));
    }
}

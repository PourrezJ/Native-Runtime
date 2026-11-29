//! The process's thread pool and its timers (kernel32's TrySubmitThreadpoolCallback and the
//! thread-pool timer calls), written over this system's threads.
//!
//! Two callers: the game through the Windows names at the end of this file, and the runtime's
//! own crates through the facade, whose callbacks have this system's calling convention. So the
//! pool itself runs plain closures (`submit`, `timer_new`), and each side wraps its callback.
//!
//! As on Windows, callbacks run on threads the pool owns, several at once and in no promised
//! order, and a callback that blocks does not hold the others back: a job that finds no idle
//! thread gets a new one, up to `MOST` (Windows' own default ceiling is 500).
//!
//! What is not written: callback environments (a pool of one's own, cleanup groups, callback
//! priorities). A call that passes one is refused with ERROR_NOT_SUPPORTED, so it shows.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub type Job = Box<dyn FnOnce() + Send>;

/// The most threads the pool makes.
const MOST: usize = 512;
/// How long a thread with nothing to do stays before it ends.
const IDLE: Duration = Duration::from_secs(30);

struct Pool {
    jobs: VecDeque<Job>,
    /// Threads waiting for a job.
    idle: usize,
    threads: usize,
}

static POOL: Mutex<Pool> = Mutex::new(Pool { jobs: VecDeque::new(), idle: 0, threads: 0 });
static WORK: Condvar = Condvar::new();

fn pool() -> MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(|e| e.into_inner())
}

/// One pool thread: it enters Windows' world first (its own thread block), since the jobs run
/// code built for Windows, then takes jobs until none has come for `IDLE`.
fn worker() {
    crate::teb::enter();
    loop {
        let job = {
            let mut p = pool();
            loop {
                if let Some(j) = p.jobs.pop_front() {
                    break j;
                }
                p.idle += 1;
                let (back, timed_out) = WORK.wait_timeout(p, IDLE).unwrap_or_else(|e| e.into_inner());
                p = back;
                p.idle -= 1;
                if timed_out.timed_out() && p.jobs.is_empty() {
                    p.threads -= 1;
                    return;
                }
            }
        };
        job();
    }
}

/// `job` handed to the pool: it runs soon on one of the pool's threads. When it cannot (the
/// pool has no thread and this system gave none), the job is given back unrun.
pub fn submit(job: Job) -> Result<(), Job> {
    let mut p = pool();
    p.jobs.push_back(job);
    // More jobs than waiting threads: one more thread, while the ceiling allows. (A thread
    // already woken for an earlier job still counts as waiting until it takes the lock, and
    // that job still counts as queued, so the comparison holds.)
    if p.jobs.len() > p.idle && p.threads < MOST {
        match std::thread::Builder::new().name("win pool".into()).spawn(worker) {
            Ok(_) => p.threads += 1,
            Err(_) if p.threads == 0 => return Err(p.jobs.pop_back().unwrap()),
            // No new thread, but the pool has some: the job waits for one of them.
            Err(_) => {}
        }
    }
    WORK.notify_one();
    Ok(())
}

/// A timer: what it runs (given its own handle, as Windows hands the timer to its callback).
struct Timer {
    run: Box<dyn Fn(usize) + Send + Sync>,
}

struct Armed {
    due: Instant,
    /// Zero: once.
    period: Duration,
}

struct Clock {
    /// By handle (the timer's address): the timer, and when it is next due if it is set.
    timers: BTreeMap<usize, (Arc<Timer>, Option<Armed>)>,
    started: bool,
}

static CLOCK: Mutex<Clock> = Mutex::new(Clock { timers: BTreeMap::new(), started: false });
static TICK: Condvar = Condvar::new();

fn clock() -> MutexGuard<'static, Clock> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one thread that watches the timers: it hands each due timer's callback to the pool and
/// sleeps until the next is due (or a timer is set or closed).
fn watch() {
    let mut c = clock();
    loop {
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        for (&handle, (timer, armed)) in c.timers.iter_mut() {
            let Some(a) = armed else { continue };
            if a.due <= now {
                let t = timer.clone();
                // A job the pool cannot take is dropped: the timer's next period, if it has
                // one, tries again.
                let _ = submit(Box::new(move || (t.run)(handle)));
                if a.period.is_zero() {
                    *armed = None;
                    continue;
                }
                a.due = now + a.period;
            }
            next = Some(next.map_or(a.due, |n| n.min(a.due)));
        }
        c = match next {
            Some(at) => TICK.wait_timeout(c, at.saturating_duration_since(Instant::now())).unwrap_or_else(|e| e.into_inner()).0,
            None => TICK.wait(c).unwrap_or_else(|e| e.into_inner()),
        };
    }
}

/// A new timer, not set: its handle, or 0 when the watching thread could not be made.
pub fn timer_new(run: Box<dyn Fn(usize) + Send + Sync>) -> usize {
    let mut c = clock();
    if !c.started {
        if std::thread::Builder::new().name("win pool timers".into()).spawn(watch).is_err() {
            return 0;
        }
        c.started = true;
    }
    let timer = Arc::new(Timer { run });
    let handle = Arc::as_ptr(&timer) as usize;
    c.timers.insert(handle, (timer, None));
    handle
}

/// The timer set to run at `due` and then every `period` (zero: once), in place of whatever it
/// was set to; `due` None: unset, so it runs no more until set again. A handle that is not an
/// open timer is left alone.
pub fn timer_set(handle: usize, due: Option<Instant>, period: Duration) {
    if let Some((_, armed)) = clock().timers.get_mut(&handle) {
        *armed = due.map(|due| Armed { due, period });
    }
    TICK.notify_all();
}

/// The timer closed: it runs no more. A callback of it already handed to the pool still runs
/// (and may be the one closing it), as on Windows.
pub fn timer_close(handle: usize) {
    clock().timers.remove(&handle);
    TICK.notify_all();
}

/// How long from now a FILETIME due time is: negative, that many 100 ns units from now;
/// positive, a moment since 1601 (already past: no wait); zero, at once.
pub fn until(due: i64) -> Duration {
    let units = if due <= 0 {
        due.unsigned_abs()
    } else {
        let mut now = 0u64;
        unsafe { crate::process::GetSystemTimePreciseAsFileTime(&mut now) };
        (due as u64).saturating_sub(now)
    };
    Duration::from_nanos(units.saturating_mul(100))
}

const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;

type Simple = unsafe extern "win64" fn(instance: usize, context: usize);
type OnTimer = unsafe extern "win64" fn(instance: usize, context: usize, timer: usize);

/// `callback(instance, context)` on a pool thread. The instance is 0: none of the functions
/// that take one (CallbackMayRunLong and the like) is written. With a callback environment the
/// call is refused (ERROR_NOT_SUPPORTED): environments are not written.
#[no_mangle]
pub unsafe extern "win64" fn TrySubmitThreadpoolCallback(callback: Option<Simple>, context: usize, environment: usize) -> i32 {
    let Some(callback) = callback else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    if environment != 0 {
        crate::fail(ERROR_NOT_SUPPORTED);
        return 0;
    }
    if submit(Box::new(move || unsafe { callback(0, context) })).is_err() {
        crate::fail(ERROR_NOT_ENOUGH_MEMORY);
        return 0;
    }
    1
}

/// A timer whose callback is `callback(instance, context, timer)` on a pool thread; not set
/// until SetThreadpoolTimer. 0 with the last error when it cannot be made, or (not written,
/// ERROR_NOT_SUPPORTED) when a callback environment is passed.
#[no_mangle]
pub unsafe extern "win64" fn CreateThreadpoolTimer(callback: Option<OnTimer>, context: usize, environment: usize) -> usize {
    let Some(callback) = callback else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    if environment != 0 {
        crate::fail(ERROR_NOT_SUPPORTED);
        return 0;
    }
    let t = timer_new(Box::new(move |timer| unsafe { callback(0, context, timer) }));
    if t == 0 {
        crate::fail(ERROR_NOT_ENOUGH_MEMORY);
    }
    t
}

/// The timer's due time (a FILETIME: negative is relative, see `until`) and period in
/// milliseconds; a null due time unsets it. The window (how far Windows may delay the callback
/// to batch it with others) is not used: the callback is handed over when it is due.
#[no_mangle]
pub unsafe extern "win64" fn SetThreadpoolTimer(timer: usize, due: *const i64, period_ms: u32, _window_ms: u32) {
    let due = (!due.is_null()).then(|| Instant::now() + until(unsafe { due.read_unaligned() }));
    timer_set(timer, due, Duration::from_millis(period_ms as u64));
}

#[no_mangle]
pub unsafe extern "win64" fn CloseThreadpoolTimer(timer: usize) {
    timer_close(timer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;

    #[test]
    fn jobs_run_on_pool_threads_that_have_their_own_thread_block_and_a_blocked_one_holds_no_other() {
        let me = std::thread::current().id();
        let (tell, hear) = channel();
        let (release, held) = channel::<()>();
        // The first job blocks until released; the others must still run, on other threads.
        let t = tell.clone();
        assert!(submit(Box::new(move || {
            let _ = held.recv();
            t.send((std::thread::current().id(), crate::teb::gs_base(), 0)).unwrap();
        }))
        .is_ok());
        for n in 1..=8 {
            let t = tell.clone();
            assert!(submit(Box::new(move || t.send((std::thread::current().id(), crate::teb::gs_base(), n)).unwrap())).is_ok());
        }
        let mut seen: Vec<usize> = Vec::new();
        for _ in 0..8 {
            let (thread, gs, n) = hear.recv_timeout(Duration::from_secs(10)).expect("a job ran while another was blocked");
            assert_ne!(thread, me, "on a pool thread");
            assert_ne!(gs, 0, "which entered Windows' world: it has a thread block");
            seen.push(n);
        }
        seen.sort();
        assert_eq!(seen, (1..=8).collect::<Vec<_>>(), "each once, and the blocked one not among them");
        release.send(()).unwrap();
        assert_eq!(hear.recv_timeout(Duration::from_secs(10)).unwrap().2, 0);
    }

    static CALLS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "win64" fn simple(instance: usize, context: usize) {
        CALLS.fetch_add(context + instance, Ordering::SeqCst);
    }

    #[test]
    fn the_windows_call_runs_its_callback_with_its_context_and_refuses_what_is_not_written() {
        unsafe {
            assert_eq!(TrySubmitThreadpoolCallback(Some(simple), 5, 0), 1);
            let end = Instant::now() + Duration::from_secs(10);
            while CALLS.load(Ordering::SeqCst) == 0 && Instant::now() < end {
                std::thread::yield_now();
            }
            assert_eq!(CALLS.load(Ordering::SeqCst), 5, "once, with its context, and instance 0");
            assert_eq!((TrySubmitThreadpoolCallback(None, 0, 0), crate::process::GetLastError()), (0, crate::ERROR_INVALID_PARAMETER));
            assert_eq!((TrySubmitThreadpoolCallback(Some(simple), 0, 0x1000), crate::process::GetLastError()), (0, ERROR_NOT_SUPPORTED), "a callback environment");
            assert_eq!((CreateThreadpoolTimer(None, 0, 0), crate::process::GetLastError()), (0, crate::ERROR_INVALID_PARAMETER));
        }
    }

    #[test]
    fn a_timer_runs_at_its_due_time_then_each_period_until_unset_or_closed() {
        // Once, 60 ms from now (a relative FILETIME, as the callers build it).
        let (tell, hear) = channel();
        let start = Instant::now();
        let once = timer_new(Box::new(move |handle| tell.send((handle, start.elapsed())).unwrap()));
        assert_ne!(once, 0);
        assert!(hear.recv_timeout(Duration::from_millis(80)).is_err(), "a new timer is not set");
        let start = Instant::now();
        timer_set(once, Some(Instant::now() + until(-600_000)), Duration::ZERO);
        let (handle, _) = hear.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(handle, once, "the callback is handed its own timer");
        assert!(start.elapsed() >= Duration::from_millis(60), "not before its time: {:?}", start.elapsed());
        assert!(hear.recv_timeout(Duration::from_millis(150)).is_err(), "and once only");
        // Set again with a period: it runs again and again, until unset.
        timer_set(once, Some(Instant::now()), Duration::from_millis(20));
        for _ in 0..3 {
            hear.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        timer_set(once, None, Duration::ZERO);
        std::thread::sleep(Duration::from_millis(60));
        while hear.try_recv().is_ok() {}
        assert!(hear.recv_timeout(Duration::from_millis(100)).is_err(), "unset: no more");
        // Closed while set: it never runs; and a closed handle is left alone.
        timer_set(once, Some(Instant::now() + Duration::from_millis(50)), Duration::ZERO);
        timer_close(once);
        assert!(hear.recv_timeout(Duration::from_millis(150)).is_err(), "closed before its time");
        timer_set(once, Some(Instant::now()), Duration::ZERO);
        timer_close(once);
        assert!(hear.recv_timeout(Duration::from_millis(80)).is_err());
    }

    static TIMED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "win64" fn on_timer(_instance: usize, context: usize, timer: usize) {
        // As the runtime's own callback does: the timer closes itself from its callback.
        unsafe { CloseThreadpoolTimer(timer) };
        TIMED.fetch_add(context, Ordering::SeqCst);
    }

    #[test]
    fn the_windows_timer_calls_take_a_filetime_and_a_timer_may_close_itself_in_its_callback() {
        unsafe {
            let t = CreateThreadpoolTimer(Some(on_timer), 3, 0);
            assert_ne!(t, 0);
            let due = -200_000i64; // 20 ms from now
            SetThreadpoolTimer(t, &due, 10, 0);
            let end = Instant::now() + Duration::from_secs(10);
            while TIMED.load(Ordering::SeqCst) == 0 && Instant::now() < end {
                std::thread::yield_now();
            }
            std::thread::sleep(Duration::from_millis(80));
            assert_eq!(TIMED.load(Ordering::SeqCst), 3, "once: it closed itself, so its period ran nothing more");
        }
        // A due time as a moment: one already past is no wait; a relative one is its length.
        assert_eq!(until(1), Duration::ZERO);
        assert_eq!(until(0), Duration::ZERO);
        assert_eq!(until(-10_000_000), Duration::from_secs(1));
        let mut now = 0u64;
        unsafe { crate::process::GetSystemTimePreciseAsFileTime(&mut now) };
        let ahead = until(now as i64 + 20_000_000);
        assert!(ahead > Duration::from_millis(1900) && ahead <= Duration::from_secs(2), "two seconds ahead read as {ahead:?}");
    }
}

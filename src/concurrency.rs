//! Interpreter-side runtime for the 0.44 concurrency builtins.
//!
//! Native programs use the C runtime emitted by `codegen::runtime`. The
//! interpreter keeps the same handle-based API in process-global registries:
//! channels carry `Int` values, mutexes track their owning thread, and
//! atomics use real atomic operations. Worker functions run on real OS
//! threads in a fresh interpreter instance; they receive one `Int` argument
//! and return `Int` (or `Unit`, which maps to 0).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle, ThreadId};
use std::time::{Duration, Instant};

pub(crate) enum ChanRecv {
    Value(i64),
    Closed,
}

struct ChannelState {
    data: VecDeque<i64>,
    cap: usize,
    closed: bool,
}

struct Channel {
    state: Mutex<ChannelState>,
    not_empty: Condvar,
    not_full: Condvar,
}

impl Channel {
    fn new(cap: usize) -> Self {
        Self {
            state: Mutex::new(ChannelState {
                data: VecDeque::new(),
                cap,
                closed: false,
            }),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    fn send(&self, value: i64) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        loop {
            if st.closed {
                return Err("send on a closed channel".to_string());
            }
            if st.data.len() < st.cap {
                st.data.push_back(value);
                self.not_empty.notify_one();
                return Ok(());
            }
            st = self.not_full.wait(st).unwrap();
        }
    }

    fn try_send(&self, value: i64) -> Result<bool, String> {
        let mut st = self.state.lock().unwrap();
        if st.closed {
            return Err("send on a closed channel".to_string());
        }
        if st.data.len() >= st.cap {
            return Ok(false);
        }
        st.data.push_back(value);
        self.not_empty.notify_one();
        Ok(true)
    }

    fn recv(&self) -> ChanRecv {
        let mut st = self.state.lock().unwrap();
        loop {
            if let Some(value) = st.data.pop_front() {
                self.not_full.notify_one();
                return ChanRecv::Value(value);
            }
            if st.closed {
                return ChanRecv::Closed;
            }
            st = self.not_empty.wait(st).unwrap();
        }
    }

    fn try_recv(&self) -> Option<i64> {
        let mut st = self.state.lock().unwrap();
        let value = st.data.pop_front();
        if value.is_some() {
            self.not_full.notify_one();
        }
        value
    }

    fn close(&self) {
        let mut st = self.state.lock().unwrap();
        if !st.closed {
            st.closed = true;
            self.not_empty.notify_all();
            self.not_full.notify_all();
        }
    }

    fn is_closed(&self) -> bool {
        self.state.lock().unwrap().closed
    }
}

struct MutexState {
    owner: Option<ThreadId>,
}

struct RamMutex {
    state: Mutex<MutexState>,
    available: Condvar,
}

impl RamMutex {
    fn new() -> Self {
        Self {
            state: Mutex::new(MutexState { owner: None }),
            available: Condvar::new(),
        }
    }

    fn lock(&self) -> Result<(), String> {
        let me = thread::current().id();
        let mut st = self.state.lock().unwrap();
        if st.owner == Some(me) {
            return Err("mutex is not reentrant (already locked by this thread)".to_string());
        }
        while st.owner.is_some() {
            st = self.available.wait(st).unwrap();
        }
        st.owner = Some(me);
        Ok(())
    }

    fn try_lock(&self) -> bool {
        let me = thread::current().id();
        let mut st = self.state.lock().unwrap();
        if st.owner.is_some() {
            return false;
        }
        st.owner = Some(me);
        true
    }

    fn unlock(&self) -> Result<(), String> {
        let me = thread::current().id();
        let mut st = self.state.lock().unwrap();
        if st.owner != Some(me) {
            return Err("unlock of a mutex not owned by this thread".to_string());
        }
        st.owner = None;
        self.available.notify_one();
        Ok(())
    }
}

struct TaskState {
    done: bool,
    result: Option<Result<i64, String>>,
}

struct TaskControl {
    state: Mutex<TaskState>,
    done_cv: Condvar,
    cancel: Arc<AtomicBool>,
}

struct TaskEntry {
    control: Arc<TaskControl>,
    join: JoinHandle<()>,
}

thread_local! {
    static CURRENT_TASK_CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

struct CurrentTaskGuard;

impl CurrentTaskGuard {
    fn new(cancel: Arc<AtomicBool>) -> Self {
        CURRENT_TASK_CANCEL.with(|cell| *cell.borrow_mut() = Some(cancel));
        Self
    }
}

impl Drop for CurrentTaskGuard {
    fn drop(&mut self) {
        CURRENT_TASK_CANCEL.with(|cell| *cell.borrow_mut() = None);
    }
}

struct Registry {
    next: i64,
    threads: HashMap<i64, JoinHandle<Result<i64, String>>>,
    tasks: HashMap<i64, TaskEntry>,
    channels: HashMap<i64, Arc<Channel>>,
    mutexes: HashMap<i64, Arc<RamMutex>>,
    atomics: HashMap<i64, Arc<AtomicI64>>,
}

fn registry() -> &'static Mutex<Registry> {
    static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
    REG.get_or_init(|| {
        Mutex::new(Registry {
            next: 1,
            threads: HashMap::new(),
            tasks: HashMap::new(),
            channels: HashMap::new(),
            mutexes: HashMap::new(),
            atomics: HashMap::new(),
        })
    })
}

fn alloc_id(reg: &mut Registry) -> i64 {
    let id = reg.next;
    reg.next += 1;
    id
}

pub(crate) fn thread_spawn<F>(worker: F) -> Result<i64, String>
where
    F: FnOnce() -> Result<i64, String> + Send + 'static,
{
    let mut reg = registry().lock().unwrap();
    let id = alloc_id(&mut reg);
    let handle = thread::Builder::new()
        .name(format!("ram-worker-{}", id))
        .spawn(worker)
        .map_err(|e| format!("cannot start thread: {}", e))?;
    reg.threads.insert(id, handle);
    Ok(id)
}

pub(crate) fn thread_join(handle: i64) -> Result<i64, String> {
    let join = registry()
        .lock()
        .unwrap()
        .threads
        .remove(&handle)
        .ok_or_else(|| "invalid or already joined thread handle".to_string())?;
    match join.join() {
        Ok(result) => result,
        Err(_) => Err("thread terminated unexpectedly".to_string()),
    }
}

pub(crate) fn task_spawn<F>(worker: F) -> Result<i64, String>
where
    F: FnOnce(Arc<AtomicBool>) -> Result<i64, String> + Send + 'static,
{
    let cancel = Arc::new(AtomicBool::new(false));
    let control = Arc::new(TaskControl {
        state: Mutex::new(TaskState {
            done: false,
            result: None,
        }),
        done_cv: Condvar::new(),
        cancel: cancel.clone(),
    });
    let mut reg = registry().lock().unwrap();
    let id = alloc_id(&mut reg);
    let ctl = control.clone();
    let handle = thread::Builder::new()
        .name(format!("ram-task-{}", id))
        .spawn(move || {
            let result = {
                let _guard = CurrentTaskGuard::new(ctl.cancel.clone());
                worker(ctl.cancel.clone())
            };
            let mut st = ctl.state.lock().unwrap();
            st.result = Some(result);
            st.done = true;
            ctl.done_cv.notify_all();
        })
        .map_err(|e| format!("cannot start async task: {}", e))?;
    reg.tasks.insert(
        id,
        TaskEntry {
            control,
            join: handle,
        },
    );
    Ok(id)
}

pub(crate) fn task_join(handle: i64) -> Result<i64, String> {
    let entry = registry()
        .lock()
        .unwrap()
        .tasks
        .remove(&handle)
        .ok_or_else(|| "invalid or already awaited task handle".to_string())?;
    let mut st = entry.control.state.lock().unwrap();
    while !st.done {
        st = entry.control.done_cv.wait(st).unwrap();
    }
    let result = st
        .result
        .take()
        .unwrap_or_else(|| Err("task terminated unexpectedly".to_string()));
    drop(st);
    match entry.join.join() {
        Ok(()) => result,
        Err(_) => Err("task terminated unexpectedly".to_string()),
    }
}

fn task_control(handle: i64) -> Result<Arc<TaskControl>, String> {
    registry()
        .lock()
        .unwrap()
        .tasks
        .get(&handle)
        .map(|e| e.control.clone())
        .ok_or_else(|| "invalid or already awaited task handle".to_string())
}

pub(crate) fn task_await_timeout(handle: i64, timeout_ms: i64) -> Result<Option<i64>, String> {
    if timeout_ms < -1 {
        return Err("task timeout must be -1 (wait forever) or non-negative".to_string());
    }
    let control = task_control(handle)?;
    let deadline = if timeout_ms < 0 {
        None
    } else {
        Some(Instant::now() + Duration::from_millis(timeout_ms as u64))
    };
    let mut st = control.state.lock().unwrap();
    loop {
        if st.done {
            break;
        }
        match deadline {
            None => {
                st = control.done_cv.wait(st).unwrap();
            }
            Some(deadline) => {
                let now = Instant::now();
                if now >= deadline {
                    return Ok(None);
                }
                let (guard, wait) = control.done_cv.wait_timeout(st, deadline - now).unwrap();
                st = guard;
                if wait.timed_out() && !st.done {
                    return Ok(None);
                }
            }
        }
    }
    drop(st);
    let entry = registry()
        .lock()
        .unwrap()
        .tasks
        .remove(&handle)
        .ok_or_else(|| "invalid or already awaited task handle".to_string())?;
    let result = entry
        .control
        .state
        .lock()
        .unwrap()
        .result
        .take()
        .unwrap_or_else(|| Err("task terminated unexpectedly".to_string()));
    match entry.join.join() {
        Ok(()) => Ok(Some(result?)),
        Err(_) => Err("task terminated unexpectedly".to_string()),
    }
}

pub(crate) fn task_try_await(handle: i64) -> Result<Option<i64>, String> {
    task_await_timeout(handle, 0)
}

pub(crate) fn task_cancel(handle: i64) -> Result<(), String> {
    let control = task_control(handle)?;
    control.cancel.store(true, Ordering::SeqCst);
    Ok(())
}

pub(crate) fn task_is_cancelled() -> bool {
    CURRENT_TASK_CANCEL.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|c| c.load(Ordering::SeqCst))
            .unwrap_or(false)
    })
}

pub(crate) fn channel_new(capacity: i64) -> Result<i64, String> {
    if !(1..=1_000_000).contains(&capacity) {
        return Err("channel capacity must be between 1 and 1000000".to_string());
    }
    let ch = Arc::new(Channel::new(capacity as usize));
    let mut reg = registry().lock().unwrap();
    let id = alloc_id(&mut reg);
    reg.channels.insert(id, ch);
    Ok(id)
}

fn channel(handle: i64) -> Result<Arc<Channel>, String> {
    registry()
        .lock()
        .unwrap()
        .channels
        .get(&handle)
        .cloned()
        .ok_or_else(|| "invalid channel handle".to_string())
}

pub(crate) fn channel_send(handle: i64, value: i64) -> Result<(), String> {
    channel(handle)?.send(value)
}

pub(crate) fn channel_try_send(handle: i64, value: i64) -> Result<bool, String> {
    channel(handle)?.try_send(value)
}

pub(crate) fn channel_recv(handle: i64) -> Result<ChanRecv, String> {
    Ok(channel(handle)?.recv())
}

pub(crate) fn channel_try_recv(handle: i64) -> Result<Option<i64>, String> {
    Ok(channel(handle)?.try_recv())
}

pub(crate) fn channel_close(handle: i64) -> Result<(), String> {
    channel(handle)?.close();
    Ok(())
}

pub(crate) fn channel_is_closed(handle: i64) -> Result<bool, String> {
    Ok(channel(handle)?.is_closed())
}

pub(crate) fn mutex_new() -> i64 {
    let m = Arc::new(RamMutex::new());
    let mut reg = registry().lock().unwrap();
    let id = alloc_id(&mut reg);
    reg.mutexes.insert(id, m);
    id
}

fn mutex(handle: i64) -> Result<Arc<RamMutex>, String> {
    registry()
        .lock()
        .unwrap()
        .mutexes
        .get(&handle)
        .cloned()
        .ok_or_else(|| "invalid mutex handle".to_string())
}

pub(crate) fn mutex_lock(handle: i64) -> Result<(), String> {
    mutex(handle)?.lock()
}

pub(crate) fn mutex_try_lock(handle: i64) -> Result<bool, String> {
    Ok(mutex(handle)?.try_lock())
}

pub(crate) fn mutex_unlock(handle: i64) -> Result<(), String> {
    mutex(handle)?.unlock()
}

pub(crate) fn atomic_new(initial: i64) -> i64 {
    let a = Arc::new(AtomicI64::new(initial));
    let mut reg = registry().lock().unwrap();
    let id = alloc_id(&mut reg);
    reg.atomics.insert(id, a);
    id
}

fn atomic(handle: i64) -> Result<Arc<AtomicI64>, String> {
    registry()
        .lock()
        .unwrap()
        .atomics
        .get(&handle)
        .cloned()
        .ok_or_else(|| "invalid atomic handle".to_string())
}

pub(crate) fn atomic_load(handle: i64) -> Result<i64, String> {
    Ok(atomic(handle)?.load(Ordering::SeqCst))
}

pub(crate) fn atomic_store(handle: i64, value: i64) -> Result<(), String> {
    atomic(handle)?.store(value, Ordering::SeqCst);
    Ok(())
}

pub(crate) fn atomic_add(handle: i64, delta: i64) -> Result<i64, String> {
    Ok(atomic(handle)?.fetch_add(delta, Ordering::SeqCst))
}

pub(crate) fn atomic_sub(handle: i64, delta: i64) -> Result<i64, String> {
    Ok(atomic(handle)?.fetch_sub(delta, Ordering::SeqCst))
}

pub(crate) fn atomic_exchange(handle: i64, value: i64) -> Result<i64, String> {
    Ok(atomic(handle)?.swap(value, Ordering::SeqCst))
}

pub(crate) fn atomic_compare_exchange(
    handle: i64,
    expected: i64,
    desired: i64,
) -> Result<bool, String> {
    Ok(atomic(handle)?
        .compare_exchange(expected, desired, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok())
}

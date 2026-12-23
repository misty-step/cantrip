//! Shared by the native view and dictation workers. Never hold a view lock
//! during a network call. Key changes invalidate in-flight results as well.
use super::{
    Duration, Failure, Instant, Model, Provider, Snapshot, Task, cleanup_provider, display_id,
    fetch,
};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

const TTL: Duration = Duration::from_secs(300);
static REVISION: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Cache {
    data: Option<Snapshot>,
    checked: Option<Instant>,
    pending: bool,
    generation: u64,
    rejected: Vec<(Task, String, Instant)>,
}

impl Cache {
    fn fresh(&self) -> bool {
        self.checked.is_some_and(|t| {
            t.elapsed()
                < if self.data.is_some() {
                    TTL
                } else {
                    Duration::from_secs(15)
                }
        })
    }

    fn update(&mut self, data: Option<Snapshot>) {
        self.rejected.retain(|(_, _, at)| at.elapsed() < TTL);
        self.data = data.map(|mut snapshot| {
            snapshot.retired.extend(
                self.rejected
                    .iter()
                    .map(|(task, id, _)| (*task, id.clone())),
            );
            snapshot
        });
        self.checked = Some(Instant::now());
        self.pending = false;
        REVISION.fetch_add(1, Ordering::Relaxed);
    }
}

fn access<R>(provider: Provider, read: impl FnOnce(&mut Cache) -> R) -> R {
    #[cfg(not(test))]
    {
        static CACHE: std::sync::LazyLock<Mutex<[Cache; 2]>> =
            std::sync::LazyLock::new(Default::default);
        read(&mut CACHE.lock().unwrap_or_else(|e| e.into_inner())[provider as usize])
    }
    #[cfg(test)]
    {
        thread_local! {static CACHE:std::cell::RefCell<[Cache;2]>=Default::default();}
        CACHE.with_borrow_mut(|cache| read(&mut cache[provider as usize]))
    }
}

#[cfg(test)]
pub(crate) fn seed_fixture(provider: Provider, rows: Vec<serde_json::Value>) {
    access(provider, |c| {
        *c = Cache::default();
        c.update(Some(Snapshot::new(provider, rows)));
    });
}

pub(crate) fn invalidate(provider: Provider) {
    access(provider, |c| {
        *c = Cache {
            generation: c.generation.wrapping_add(1),
            ..Default::default()
        }
    });
    REVISION.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

fn refresh(provider: Provider, force: bool) -> Result<(), Failure> {
    // Serialize only workers for the same provider (including parallel windows).
    static LOAD: [Mutex<()>; 2] = [Mutex::new(()), Mutex::new(())];
    let _guard = LOAD[provider as usize]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (fresh, generation) = access(provider, |c| (c.fresh(), c.generation));
    if cfg!(test) || (fresh && !force) {
        return Ok(());
    }
    let result = fetch(provider).map(|rows| Snapshot::new(provider, rows));
    let status = result.as_ref().map(|_| ()).map_err(|e| *e);
    access(provider, |c| {
        if generation != c.generation {
            return Err(Failure::Unavailable);
        }
        if result.is_ok()
            || !c.fresh()
            || matches!(status, Err(Failure::Rejected | Failure::MissingKey))
        {
            c.update(result.ok());
        }
        c.pending = false;
        status
    })
}

pub(crate) fn discover(provider: Provider, task: Task) -> Result<Vec<Model>, Failure> {
    refresh(provider, true)?;
    access(provider, |c| {
        c.data
            .as_ref()
            .map(|s| s.eligible(task))
            .ok_or(Failure::Unavailable)
    })
}

pub(crate) fn warm(provider: Provider, on_loaded: impl FnOnce() + Send + 'static) {
    if cfg!(test)
        || super::super::offline::forced()
        || !access(provider, |c| {
            if c.fresh() || c.pending {
                return false;
            }
            c.pending = true;
            true
        })
    {
        return;
    }
    if std::thread::Builder::new()
        .name("cantrip-capabilities".into())
        .spawn(move || {
            let _ = refresh(provider, false);
            on_loaded();
        })
        .is_err()
    {
        access(provider, |c| c.update(None));
    }
}

fn read<T: Default>(provider: Provider, f: impl FnOnce(&Snapshot) -> T) -> T {
    access(provider, |c| {
        c.data
            .as_ref()
            .filter(|_| c.fresh())
            .map(f)
            .unwrap_or_default()
    })
}

pub(crate) fn unavailable(provider: Provider, task: Task, saved: &str) -> bool {
    access(provider, |c| {
        c.rejected
            .iter()
            .any(|(t, id, at)| *t == task && id == saved && at.elapsed() < TTL)
            || (c.fresh() && c.data.as_ref().is_some_and(|s| s.unavailable(task, saved)))
    })
}

pub(crate) fn replacement(provider: Provider, task: Task, saved: &str) -> Option<Model> {
    read(provider, |s| s.replacement(task, saved))
}

pub(crate) fn resolve(provider: Provider, task: Task, saved: &str) -> Option<Model> {
    let _ = refresh(provider, false);
    replacement(provider, task, saved)
}

pub(crate) fn retire(provider: Provider, task: Task, failed: &str) -> Option<Model> {
    let first = access(provider, |c| {
        if let Some(snapshot) = &mut c.data {
            snapshot.retired.insert((task, failed.into()));
        }
        let first = !c
            .rejected
            .iter()
            .any(|(t, id, at)| *t == task && id == failed && at.elapsed() < TTL);
        if first {
            c.rejected.push((task, failed.into(), Instant::now()));
        }
        first
    });
    REVISION.fetch_add(1, Ordering::Relaxed);
    if first {
        let _ = refresh(provider, true);
    }
    replacement(provider, task, failed)
}

pub(crate) fn dedicated_transcription(id: &str) -> bool {
    read(Provider::Gemini, |s| {
        s.find(id).is_some_and(|e| e.dedicated)
    })
}

pub(crate) fn levels(selection: &str) -> Vec<&'static str> {
    read(cleanup_provider(selection), |s| {
        s.levels(display_id(selection))
    })
}

/// What the model does without a chosen level.
pub(crate) fn default_level(selection: &str) -> &'static str {
    read(cleanup_provider(selection), |s| {
        s.default_level(display_id(selection))
    })
}

pub(crate) fn thinking_budget(selection: &str) -> bool {
    read(Provider::Gemini, |s| {
        s.find(display_id(selection)).is_some_and(|e| e.budget)
    })
}

pub(crate) fn name(provider: Provider, id: &str) -> Option<String> {
    read(provider, |s| s.find(id).map(|e| e.model.name.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Replay histories generated by @anomaly/tear. Only the network and
    // provider account are synthetic; use the actual shared cache transitions.
    #[test]
    fn catalog_history() {
        let p = Provider::OpenRouter;
        let saved = "sample/saved";
        let history =
            std::env::var("CANTRIP_CATALOG_HISTORY").unwrap_or_else(|_| "LMRLOLCML".into());
        let mut rejected = false;
        let mut listed = None;
        for action in history.chars() {
            match action {
                'L' | 'M' => {
                    let model = |id: &str| json!({"id":id,"architecture":{"input_modalities":["text","audio"],"output_modalities":["text"]}});
                    let mut rows = vec![model("sample/other")];
                    if action == 'L' {
                        rows.insert(0, model(saved));
                    }
                    listed = Some(action == 'L');
                    access(p, |c| c.update(Some(Snapshot::new(p, rows))));
                }
                'R' => {
                    retire(p, Task::Speech, saved);
                    rejected = true;
                }
                'O' => {
                    access(p, |c| c.update(None));
                    listed = None;
                }
                'C' => {
                    invalidate(p);
                    listed = None;
                    rejected = false;
                }
                _ => unreachable!(),
            }
            let missing = listed == Some(false);
            assert_eq!(unavailable(p, Task::Speech, saved), missing || rejected);
            assert_eq!(unavailable(p, Task::Cleanup, saved), missing);
            let actual = resolve(p, Task::Speech, saved);
            assert_eq!(
                actual.as_ref().map(|m| m.id.as_str()),
                (listed.is_some() && (missing || rejected)).then_some("sample/other")
            );
        }
    }
}

//! Uploaded songs waiting to be split, one at a time on a worker thread; the stems land in a folder per job.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::audio::{decode, write_wav};
use crate::mdx::SpecModel;
use crate::split::{split_song, Stage};
use crate::types::{Error, MdxSpec, Stem, Stereo, SAMPLE_RATE};

/// Finished jobs kept on disk; older ones are deleted (each is about 60 MB per stem for a 3-minute song).
pub const KEEP: usize = 3;
const UPLOAD: &str = "upload";

/// A whole split, so the server can run real models or stand-ins.
pub trait Splitter: Send {
    fn split(
        &mut self,
        mix: &Stereo,
        progress: &mut dyn FnMut(Stem, usize, usize),
    ) -> Result<Vec<(Stem, Stereo)>, Error>;
}

/// The two-model split of `split_song`.
pub struct TwoStage<V: SpecModel, K: SpecModel> {
    pub vocals: (V, MdxSpec),
    pub karaoke: (K, MdxSpec),
}

impl<V: SpecModel + Send, K: SpecModel + Send> Splitter for TwoStage<V, K> {
    fn split(
        &mut self,
        mix: &Stereo,
        progress: &mut dyn FnMut(Stem, usize, usize),
    ) -> Result<Vec<(Stem, Stereo)>, Error> {
        split_song(
            &mut Stage {
                model: &mut self.vocals.0,
                spec: self.vocals.1,
            },
            &mut Stage {
                model: &mut self.karaoke.0,
                spec: self.karaoke.1,
            },
            mix,
            progress,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobState {
    Queued,
    /// `stem` is the model's step: `Vocals` (voices / music) or `Lead` (lead / backing).
    Running {
        stem: Stem,
        done: usize,
        total: usize,
    },
    Done {
        secs: f32,
    },
    Failed(String),
}

impl JobState {
    pub fn to_json(&self) -> Value {
        match self {
            JobState::Queued => json!({ "state": "queued" }),
            JobState::Running { stem, done, total } => {
                let step = match stem {
                    Stem::Vocals => "voices",
                    _ => "lead",
                };
                json!({ "state": "running", "step": step, "done": done, "total": total })
            }
            JobState::Done { secs } => {
                let files: Vec<&str> = Stem::ALL.iter().map(|s| s.file_name()).collect();
                json!({ "state": "done", "secs": secs, "files": files })
            }
            JobState::Failed(why) => json!({ "state": "failed", "error": why }),
        }
    }
}

pub struct Jobs {
    root: PathBuf,
    states: Mutex<BTreeMap<u64, JobState>>,
    next: AtomicU64,
    queue: Mutex<Sender<u64>>,
}

impl Jobs {
    /// Jobs under `root` (emptied first), fed to the worker through `queue`.
    pub fn new(root: PathBuf, queue: Sender<u64>) -> Result<Self, Error> {
        match std::fs::remove_dir_all(&root) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        std::fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            states: Mutex::new(BTreeMap::new()),
            next: AtomicU64::new(1),
            queue: Mutex::new(queue),
        })
    }

    fn dir(&self, id: u64) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// Saves an upload and queues it; returns its id.
    pub fn add(&self, upload: &mut dyn std::io::Read) -> Result<u64, Error> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.set(id, JobState::Queued);
        let saved = (|| {
            std::fs::create_dir_all(self.dir(id))?;
            let mut file = std::fs::File::create(self.dir(id).join(UPLOAD))?;
            std::io::copy(upload, &mut file)?;
            Ok::<_, Error>(())
        })();
        if let Err(e) = saved {
            self.forget(id);
            return Err(e);
        }
        let _ = self.queue.lock().map(|q| q.send(id));
        Ok(id)
    }

    pub fn state(&self, id: u64) -> Option<JobState> {
        self.lock().get(&id).cloned()
    }

    /// A finished job's stem file.
    pub fn file(&self, id: u64, stem: Stem) -> Option<PathBuf> {
        match self.state(id)? {
            JobState::Done { .. } => Some(self.dir(id).join(stem.file_name())),
            _ => None,
        }
    }

    fn set(&self, id: u64, state: JobState) {
        self.lock().insert(id, state);
    }

    fn forget(&self, id: u64) {
        self.lock().remove(&id);
        let _ = std::fs::remove_dir_all(self.dir(id));
    }

    /// Drops the oldest finished jobs beyond `KEEP`.
    fn prune(&self) {
        let finished: Vec<u64> = self
            .lock()
            .iter()
            .filter(|(_, s)| matches!(s, JobState::Done { .. } | JobState::Failed(_)))
            .map(|(id, _)| *id)
            .collect();
        for id in finished.iter().take(finished.len().saturating_sub(KEEP)) {
            self.forget(*id);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, JobState>> {
        self.states
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn run(&self, id: u64, splitter: &mut dyn Splitter) -> Result<f32, Error> {
        let dir = self.dir(id);
        let mix = decode(&dir.join(UPLOAD))?;
        let _ = std::fs::remove_file(dir.join(UPLOAD));
        let stems = splitter.split(&mix, &mut |stem, done, total| {
            self.set(id, JobState::Running { stem, done, total })
        })?;
        write_all(&dir, &stems)?;
        Ok(mix[0].len() as f32 / SAMPLE_RATE as f32)
    }
}

fn write_all(dir: &Path, stems: &[(Stem, Stereo)]) -> Result<(), Error> {
    for (stem, sound) in stems {
        write_wav(&dir.join(stem.file_name()), sound)?;
    }
    Ok(())
}

/// Splits queued jobs one by one until the queue closes.
pub fn work(jobs: Arc<Jobs>, queue: Receiver<u64>, mut splitter: impl Splitter) {
    for id in queue {
        let state = match jobs.run(id, &mut splitter) {
            Ok(secs) => JobState::Done { secs },
            Err(e) => JobState::Failed(e.to_string()),
        };
        eprintln!("job {id}: {state:?}");
        jobs.set(id, state);
        jobs.prune();
    }
}

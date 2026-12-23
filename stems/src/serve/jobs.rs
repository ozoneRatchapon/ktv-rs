//! Uploaded songs waiting to be split, one at a time on a worker thread; the stems land in a folder per job.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::audio::{decode, write_wav};
use crate::demucs::WaveModel;
use crate::mdx::SpecModel;
use crate::split::Pipeline;
use crate::types::{Error, Instruments, Stem, Stereo, Voices, SAMPLE_RATE};

/// Finished jobs kept on disk; older ones are deleted (each is about 60 MB per stem for a 3-minute song, 7 or 9 stems).
pub const KEEP: usize = 3;
const UPLOAD: &str = "upload";

/// A whole split, so the server can run real models or stand-ins.
pub trait Splitter: Send {
    fn split(
        &mut self,
        mix: &Stereo,
        instruments: Instruments,
        progress: &mut dyn FnMut(Stem, usize, usize),
    ) -> Result<Vec<(Stem, Stereo)>, Error>;
}

impl<M: SpecModel + Send, W: WaveModel + Send> Splitter for Pipeline<M, W> {
    fn split(
        &mut self,
        mix: &Stereo,
        instruments: Instruments,
        progress: &mut dyn FnMut(Stem, usize, usize),
    ) -> Result<Vec<(Stem, Stereo)>, Error> {
        Pipeline::split(self, mix, instruments, progress)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobState {
    Queued,
    /// `stem` is the model's step: `Vocals` (voices / music), `Lead` (lead / backing), `Drums`, `Bass`, or `Guitar`
    /// (all the instruments at once).
    Running {
        stem: Stem,
        done: usize,
        total: usize,
    },
    Done {
        secs: f32,
        stems: Vec<Stem>,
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
                    Stem::Drums => "drums",
                    Stem::Bass => "bass",
                    Stem::Guitar | Stem::Piano => "guitar",
                    _ => "lead",
                };
                json!({ "state": "running", "step": step, "done": done, "total": total })
            }
            JobState::Done { secs, stems } => {
                let files: Vec<&str> = stems.iter().map(|s| s.file_name()).collect();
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
    queue: Mutex<Sender<(u64, Instruments)>>,
    most: Instruments,
    voices: Voices,
}

impl Jobs {
    /// Jobs under `root` (emptied first), fed to the worker through `queue`, which can split up to `most` and takes
    /// the voices out with `voices`.
    pub fn new(
        root: PathBuf,
        queue: Sender<(u64, Instruments)>,
        most: Instruments,
        voices: Voices,
    ) -> Result<Self, Error> {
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
            most,
            voices,
        })
    }

    /// The most the worker can split the music into.
    pub fn most(&self) -> Instruments {
        self.most
    }

    /// The model the worker takes the voices out with.
    pub fn voices(&self) -> Voices {
        self.voices
    }

    fn dir(&self, id: u64) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// Saves an upload and queues it, to be split into `instruments`; returns its id.
    pub fn add(
        &self,
        upload: &mut dyn std::io::Read,
        instruments: Instruments,
    ) -> Result<u64, Error> {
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
        let _ = self.queue.lock().map(|q| q.send((id, instruments)));
        Ok(id)
    }

    pub fn state(&self, id: u64) -> Option<JobState> {
        self.lock().get(&id).cloned()
    }

    /// A finished job's stem file.
    pub fn file(&self, id: u64, stem: Stem) -> Option<PathBuf> {
        match self.state(id)? {
            JobState::Done { stems, .. } if stems.contains(&stem) => {
                Some(self.dir(id).join(stem.file_name()))
            }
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

    fn run(
        &self,
        id: u64,
        instruments: Instruments,
        splitter: &mut dyn Splitter,
    ) -> Result<JobState, Error> {
        let dir = self.dir(id);
        let mix = decode(&dir.join(UPLOAD))?;
        let _ = std::fs::remove_file(dir.join(UPLOAD));
        let stems = splitter.split(&mix, instruments, &mut |stem, done, total| {
            self.set(id, JobState::Running { stem, done, total })
        })?;
        write_all(&dir, &stems)?;
        Ok(JobState::Done {
            secs: mix[0].len() as f32 / SAMPLE_RATE as f32,
            stems: stems.iter().map(|(stem, _)| *stem).collect(),
        })
    }
}

fn write_all(dir: &Path, stems: &[(Stem, Stereo)]) -> Result<(), Error> {
    for (stem, sound) in stems {
        write_wav(&dir.join(stem.file_name()), sound)?;
    }
    Ok(())
}

/// Splits queued jobs one by one until the queue closes.
pub fn work(jobs: Arc<Jobs>, queue: Receiver<(u64, Instruments)>, mut splitter: impl Splitter) {
    for (id, instruments) in queue {
        let state = jobs
            .run(id, instruments, &mut splitter)
            .unwrap_or_else(|e| JobState::Failed(e.to_string()));
        eprintln!("job {id}: {state:?}");
        jobs.set(id, state);
        jobs.prune();
    }
}

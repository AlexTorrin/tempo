use adapters::Library;
use engine::{Installation, Queue};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    executable: PathBuf,
    digest: [u8; 32],
}

pub(super) fn save(file: &Path, executable: PathBuf, queue: &Queue) -> io::Result<()> {
    let digest = queue
        .pinned_executable()
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut temp =
        tempfile::NamedTempFile::new_in(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    serde_json::to_writer(&mut temp, &Trusted { executable, digest })?;
    temp.as_file().sync_all()?;
    temp.persist(file)?;
    Ok(())
}

pub(super) async fn load(file: &Path, db: &Library) -> Option<Queue> {
    let meta = fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.len() > 32768 {
        return None;
    }
    let Trusted { executable, digest } = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    if !executable.is_absolute() || executable.canonicalize().ok()? != executable {
        return None;
    }
    let queue = Queue::pinned(
        Installation {
            executable,
            networks: vec![],
        },
        db.engine_cache(),
        16,
        512,
    )
    .await
    .ok()?;
    (queue.pinned_executable()? == digest).then_some(queue)
}

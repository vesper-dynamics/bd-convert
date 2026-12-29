//! Read-only discovery and exact destination planning.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub const EXTENSIONS: &[&str] = &[
    "flac", "wav", "aiff", "aif", "m4a", "aac", "ogg", "opus", "wma", "ape", "wv", "alac", "mp3",
];
const MAX_FILES: usize = 20_000;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    #[default]
    V0,
    V2,
    Cbr320,
    Cbr256,
    Cbr192,
}
impl Preset {
    pub const ALL: [Self; 5] = [Self::V0, Self::V2, Self::Cbr320, Self::Cbr256, Self::Cbr192];
    pub fn label(self) -> &'static str {
        match self {
            Self::V0 => "V0 · best VBR",
            Self::V2 => "V2 · high VBR",
            Self::Cbr320 => "320 kbps CBR",
            Self::Cbr256 => "256 kbps CBR",
            Self::Cbr192 => "192 kbps CBR",
        }
    }
    pub fn args(self) -> [&'static str; 2] {
        match self {
            Self::V0 => ["-q:a", "0"],
            Self::V2 => ["-q:a", "2"],
            Self::Cbr320 => ["-b:a", "320k"],
            Self::Cbr256 => ["-b:a", "256k"],
            Self::Cbr192 => ["-b:a", "192k"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: i64,
    ns: i64,
    ctime: i64,
    cns: i64,
}
impl Identity {
    pub fn read(path: &Path) -> Result<Self, String> {
        let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if !m.is_file() || m.len() == 0 {
            return Err("Source must be a nonempty regular file".into());
        }
        Ok(Self {
            dev: m.dev(),
            ino: m.ino(),
            len: m.len(),
            mtime: m.mtime(),
            ns: m.mtime_nsec(),
            ctime: m.ctime(),
            cns: m.ctime_nsec(),
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub source: PathBuf,
    pub target: PathBuf,
    pub preset: Preset,
    pub identity: Identity,
}
#[derive(Debug, Clone)]
pub struct Rejected {
    pub path: PathBuf,
    pub reason: String,
}
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub jobs: Vec<Job>,
    pub rejected: Vec<Rejected>,
}
fn supported(p: &Path) -> bool {
    p.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| EXTENSIONS.iter().any(|y| x.eq_ignore_ascii_case(y)))
}
pub fn discover(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    fn walk(
        path: &Path,
        depth: usize,
        files: &mut BTreeSet<PathBuf>,
        visited: &mut usize,
    ) -> Result<(), String> {
        *visited += 1;
        if depth > 64 || *visited > 100_000 || files.len() >= MAX_FILES {
            return Err("Selection exceeds the bounded folder scan".into());
        }
        let m = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if m.file_type().is_symlink() {
            return Ok(());
        }
        if m.is_dir() {
            for e in fs::read_dir(path).map_err(|e| e.to_string())? {
                walk(
                    &e.map_err(|e| e.to_string())?.path(),
                    depth + 1,
                    files,
                    visited,
                )?;
            }
        } else if m.is_file() && supported(path) && m.len() > 0 {
            files.insert(path.canonicalize().map_err(|e| e.to_string())?);
        }
        Ok(())
    }
    let mut files = BTreeSet::new();
    let mut visited = 0;
    for p in inputs {
        walk(p, 0, &mut files, &mut visited)?;
    }
    Ok(files.into_iter().collect())
}
pub fn make_plan(
    inputs: &[PathBuf],
    output: Option<&Path>,
    preset: Preset,
) -> Result<Plan, String> {
    let output = output
        .map(|p| {
            let canonical = p.canonicalize().map_err(|e| e.to_string())?;
            if !canonical.is_dir() {
                return Err("Output must be an existing directory".to_owned());
            }
            Ok(canonical)
        })
        .transpose()?;
    let mut result = Plan::default();
    let mut targets = BTreeMap::<PathBuf, usize>::new();
    for source in inputs {
        let reject = |reason: String| Rejected {
            path: source.clone(),
            reason,
        };
        if !supported(source) {
            result
                .rejected
                .push(reject("Unsupported audio extension".into()));
            continue;
        }
        let identity = match Identity::read(source) {
            Ok(x) => x,
            Err(e) => {
                result.rejected.push(reject(e));
                continue;
            }
        };
        let source = source.canonicalize().map_err(|e| e.to_string())?;
        let Some(name) = source.file_stem() else {
            continue;
        };
        let parent = output
            .as_deref()
            .or(source.parent())
            .ok_or("Missing output directory")?;
        // with_extension on a stem truncates dotted names: append exactly once instead.
        let mut filename = name.to_os_string();
        filename.push(".mp3");
        let target = parent.join(filename);
        if source == target || fs::symlink_metadata(&target).is_ok() {
            result.rejected.push(Rejected {
                path: source,
                reason: "Destination exists or is the source; skipped".into(),
            });
            continue;
        }
        *targets.entry(target.clone()).or_default() += 1;
        result.jobs.push(Job {
            source,
            target,
            preset,
            identity,
        });
    }
    result.jobs.retain(|job| {
        if targets[&job.target] > 1 {
            result.rejected.push(Rejected {
                path: job.source.clone(),
                reason: "Multiple inputs have the same MP3 destination; skipped".into(),
            });
            false
        } else {
            true
        }
    });
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_plan() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.b.flac"), b"source").unwrap();
        fs::write(root.join("same.flac"), b"one").unwrap();
        fs::write(root.join("same.wav"), b"two").unwrap();
        fs::write(root.join("old.flac"), b"three").unwrap();
        fs::write(root.join("old.mp3"), b"old").unwrap();
        std::os::unix::fs::symlink(root.join("a.b.flac"), root.join("link.flac")).unwrap();
        let inputs = discover(&[root.into()]).unwrap();
        let plan = make_plan(&inputs, None, Preset::V0).unwrap();
        assert_eq!(plan.jobs.len(), 1);
        assert_eq!(plan.jobs[0].target, root.join("a.b.mp3"));
        assert_eq!(fs::read(root.join("old.mp3")).unwrap(), b"old");
        assert_eq!(plan.rejected.len(), 4);
        assert_eq!(Preset::V0.args(), ["-q:a", "0"]);
    }
}

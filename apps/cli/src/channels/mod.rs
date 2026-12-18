//! Local content-addressed releases. Stage files first, then atomically switch a single manifest.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
mod render;
type Files = BTreeMap<String, Vec<u8>>;
type Outputs = BTreeMap<String, Files>;
type Index = BTreeMap<String, String>;
type Release = BTreeMap<String, Index>;

#[derive(clap::Args)]
pub struct Input {
    id: String,
    /// Defaults to ID.channels.json. Bundle paths are relative to the config.
    #[arg(long)]
    config: Option<PathBuf>,
}
#[derive(clap::Args)]
pub struct Review {
    /// Preview only (default).
    #[arg(long, conflicts_with = "apply")]
    dry_run: bool,
    /// Digest printed by the corresponding dry run.
    #[arg(long)]
    apply: Option<String>,
}
pub enum Mode {
    Build,
    Diff(Option<PathBuf>),
    Sync(Review),
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    generation: u64,
    current: Release,
    previous: Option<Release>,
}
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn digest<T: Serialize>(v: &T) -> Result<String> {
    Ok(hash(&serde_json::to_vec(v)?))
}
fn index(files: &Files) -> Index {
    files.iter().map(|(k, v)| (k.clone(), hash(v))).collect()
}
fn directory(w: &Path, id: &str) -> Result<PathBuf> {
    check_id(id)?;
    let mut path = w.to_path_buf();
    for component in ["channels", id] {
        path.push(component);
        ensure!(!path.is_symlink(), "refusing linked directory");
    }
    Ok(path)
}
fn lock(path: &Path) -> Result<fs::File> {
    fs::create_dir_all(path)?;
    let p = path.join(".lock");
    ensure!(!p.is_symlink(), "linked lock");
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(p)?;
    f.try_lock().context("channel store busy")?;
    Ok(f)
}
fn read_state(path: &Path) -> Result<State> {
    let head = path.join("HEAD.json");
    ensure!(!head.is_symlink(), "linked HEAD");
    if head.try_exists()? {
        Ok(serde_json::from_slice(&fs::read(head)?)?)
    } else {
        Ok(State::default())
    }
}
fn location(path: &Path, channel: &str, files: &Index) -> Result<PathBuf> {
    ensure!(
        matches!(channel, "github" | "zola" | "wechat"),
        "unknown channel"
    );
    Ok(path.join(format!("{channel}-{}", digest(files)?)))
}
fn inventory(root: &Path, dir: &Path, files: &mut Index) -> Result<()> {
    ensure!(!dir.is_symlink(), "linked output");
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            inventory(root, &p, files)?;
        } else {
            ensure!(e.file_type()?.is_file(), "linked or special file");
            files.insert(
                p.strip_prefix(root)?
                    .to_str()
                    .context("non-UTF8 output")?
                    .replace('\\', "/"),
                hash(&fs::read(p)?),
            );
        }
    }
    Ok(())
}
fn validate(path: &Path, release: &Release) -> Result<()> {
    ensure!(
        release.is_empty() || release.len() == 3,
        "incomplete release"
    );
    for (ch, expected) in release {
        let root = location(path, ch, expected)?;
        let mut got = Index::new();
        inventory(&root, &root, &mut got).context("missing or invalid channel object")?;
        ensure!(
            got == *expected,
            "conflict: {ch} output edited, preserve changes before continuing"
        );
    }
    Ok(())
}
fn stage(path: &Path, out: &Outputs, next: &Release) -> Result<()> {
    for (ch, files) in out {
        let target = location(path, ch, &next[ch])?;
        ensure!(!target.is_symlink(), "linked output");
        if !target.try_exists()? {
            let tmp = tempfile::Builder::new()
                .prefix(".stage-")
                .tempdir_in(path)?;
            for (file, data) in files {
                let p = tmp.path().join(file);
                fs::create_dir_all(p.parent().unwrap())?;
                fs::write(p, data)?;
            }
            fs::rename(tmp.path(), &target)?;
        }
        writeln!(std::io::stdout(), "{ch} {}", target.display())?;
    }
    validate(path, next)
}
fn diff(before: &Release, after: &Release) -> Result<()> {
    for (ch, expected) in after {
        let empty = Index::new();
        let old = before.get(ch).unwrap_or(&empty);
        for k in old.keys().chain(expected.keys()).collect::<BTreeSet<_>>() {
            let op = match (old.get(k), expected.get(k)) {
                (None, Some(_)) => "+",
                (Some(_), None) => "-",
                (Some(a), Some(b)) if a != b => "~",
                _ => continue,
            };
            writeln!(std::io::stdout(), "{op} {ch}/{k}")?;
        }
        if old == expected {
            writeln!(std::io::stdout(), "= {ch} unchanged")?;
        }
    }
    Ok(())
}
fn switch(
    path: &Path,
    state: &State,
    next: &Release,
    review: Review,
    out: Option<&Outputs>,
) -> Result<()> {
    let action = if out.is_some() { "sync" } else { "rollback" };
    let token = digest(&(action, path, state, next))?;
    diff(&state.current, next)?;
    if state.current == *next {
        ensure!(review.apply.is_none(), "already active; stale review");
        writeln!(std::io::stdout(), "No changes")?;
        return Ok(());
    }
    let Some(approved) = review.apply else {
        writeln!(std::io::stdout(), "{action} --apply {token}")?;
        return Ok(());
    };
    ensure!(approved == token, "stale review, repeat dry run");
    if let Some(files) = out {
        stage(path, files, next)?;
    }
    validate(path, &state.current)?;
    validate(path, next)?;
    let updated = State {
        generation: state
            .generation
            .checked_add(1)
            .context("generation overflow")?,
        current: next.clone(),
        previous: (!state.current.is_empty()).then(|| state.current.clone()),
    };
    let mut f = tempfile::NamedTempFile::new_in(path)?;
    f.write_all(&serde_json::to_vec_pretty(&updated)?)?;
    f.as_file().sync_all()?;
    f.persist(path.join("HEAD.json"))?;
    writeln!(
        std::io::stdout(),
        "Activated local generation {}",
        updated.generation
    )?;
    Ok(())
}
pub fn generate(w: &Path, input: Input, mode: Mode) -> Result<()> {
    let path = directory(w, &input.id)?;
    let write = matches!(
        &mode,
        Mode::Build | Mode::Sync(Review { apply: Some(_), .. })
    );
    let _guard = write.then(|| lock(&path)).transpose()?;
    let state = read_state(&path)?;
    validate(&path, &state.current)?;
    let files = render::render(&input)?;
    let next = files.iter().map(|(ch, f)| (ch.clone(), index(f))).collect();
    match mode {
        Mode::Build => stage(&path, &files, &next),
        Mode::Diff(against) => {
            if let Some(dir) = against {
                ensure!(dir.is_dir(), "missing comparison directory");
                let mut mirror = Release::new();
                for ch in next.keys() {
                    let root = dir.join(ch);
                    let mut idx = Index::new();
                    if root.try_exists()? {
                        inventory(&root, &root, &mut idx)?;
                    }
                    mirror.insert(ch.clone(), idx);
                }
                diff(&mirror, &next)?;
            } else {
                diff(&state.current, &next)?;
            }
            Ok(())
        }
        Mode::Sync(r) => switch(&path, &state, &next, r, Some(&files)),
    }
}
pub fn inspect(w: &Path, id: &str, rollback: Option<Review>) -> Result<()> {
    let path = directory(w, id)?;
    let _guard = rollback
        .as_ref()
        .is_some_and(|r| r.apply.is_some())
        .then(|| lock(&path))
        .transpose()?;
    let state = read_state(&path)?;
    validate(&path, &state.current)?;
    if let Some(r) = rollback {
        let previous = state.previous.as_ref().context("no preceding release")?;
        validate(&path, previous)?;
        switch(&path, &state, previous, r, None)
    } else {
        writeln!(
            std::io::stdout(),
            "Local generation {} · no remote writes",
            state.generation
        )?;
        for (ch, idx) in &state.current {
            writeln!(
                std::io::stdout(),
                "{ch} {}",
                location(&path, ch, idx)?.display()
            )?;
        }
        Ok(())
    }
}

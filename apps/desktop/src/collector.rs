//! Only the launch agent uses the due gate. Manual sync remains explicit.
use super::*;
use time::{Date, Duration, OffsetDateTime, macros::format_description};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Run {
    slot: String,
    attempts: u32,
    finished: i64,
    retry: i64,
    ok: bool,
}
fn slot(local: &str) -> Result<String> {
    let dt = time::PrimitiveDateTime::parse(
        local.trim(),
        format_description!("[year]-[month]-[day] [hour]:[minute]"),
    )?;
    let day: Date = if dt.hour() < 9 {
        dt.date() - Duration::DAY
    } else {
        dt.date()
    };
    Ok(day.to_string())
}
fn tick(
    path: &Path,
    key: String,
    now: i64,
    mut collect: impl FnMut() -> Result<()>,
    notify: impl FnOnce(),
) -> Result<()> {
    let mut run: Run = if path.try_exists()? {
        serde_json::from_slice(&fs::read(path)?)?
    } else {
        Run::default()
    };
    if key < run.slot || (key == run.slot && (run.ok || now < run.retry)) {
        return Ok(());
    }
    if key != run.slot {
        run = Run {
            slot: key,
            ..Run::default()
        };
    }
    let started = std::time::Instant::now();
    let result = collect();
    run.attempts = run.attempts.saturating_add(1);
    run.finished = now + started.elapsed().as_secs() as i64;
    run.ok = result.is_ok();
    run.retry = if run.ok {
        0
    } else {
        run.finished + 1800 * (1_i64 << ((run.attempts - 1).min(3)))
    };
    daily::atomic(path, &serde_json::to_vec(&run)?)?;
    if !run.ok && run.attempts == 1 {
        notify();
    }
    result
}
pub fn scheduled(base: &Path) -> Result<()> {
    let local = std::process::Command::new("/bin/date")
        .arg("+%Y-%m-%d %H:%M")
        .output()?;
    ensure!(local.status.success(), "无法读取本地日期");
    let key = slot(std::str::from_utf8(&local.stdout)?)?;
    let dir = catalog::file(base, "analytics/official")?;
    ensure!(dir.is_dir(), "请先绑定统计账号");
    let guard = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(catalog::file(&dir, "agent.lock")?)?;
    if let Err(e) = guard.try_lock() {
        return match e {
            std::fs::TryLockError::WouldBlock => Ok(()),
            std::fs::TryLockError::Error(e) => Err(e.into()),
        };
    }
    tick(
        &catalog::file(&dir, "agent.json")?,
        key,
        OffsetDateTime::now_utc().unix_timestamp(),
        || official::sync(base, None, 3),
        || {
            if let Ok(p) = catalog::bytes(base, "settings/preferences.json")
                && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&p)
                && v["native"] == true
                && v["alerts"] != false
            {
                alerts::background_failure();
            }
        },
    )
}

#[test]
fn login_wake_backoff_and_replay() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let p = tmp.path().join("agent.json");
    assert_eq!(slot("2028-03-01 08:59")?, "2028-02-29");
    let k = slot("2028-03-01 09:00")?;
    let mut notices = 0;
    for t in [0, 1800] {
        assert!(
            tick(
                &p,
                k.clone(),
                t,
                || anyhow::bail!("offline"),
                || notices += 1
            )
            .is_err()
        );
    }
    assert_eq!(notices, 1);
    tick(&p, k.clone(), 5399, || panic!(), || panic!())?;
    tick(&p, k.clone(), 5400, || Ok(()), || panic!())?;
    tick(&p, k, 9000, || panic!(), || panic!())?;
    tick(
        &p,
        slot("2028-03-03 12:00")?,
        190000,
        || Ok(()),
        || panic!(),
    )?;
    Ok(())
}

#[test]
fn concurrent_wake_is_a_noop() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("analytics/official");
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("agent.lock"))?;
    lock.try_lock()?;
    scheduled(tmp.path())?;
    assert!(!dir.join("agent.json").exists());
    assert!(!dir.join("stats.sqlite3").exists());
    Ok(())
}

//! One authenticated account per batch. Never replay writes.
use super::*;
use std::{cell::Cell, time::Duration};

struct Reads<A> {
    api: A,
    limit: u8,
    retried: Cell<usize>,
}
impl<A> Reads<A> {
    fn retry<T>(&self, mut read: impl FnMut() -> Result<T>) -> Result<T> {
        for n in 0..=self.limit {
            match read() {
                Err(e) if n < self.limit && e.is::<api::Transient>() => {
                    self.retried.set(self.retried.get() + 1);
                    if !cfg!(test) {
                        std::thread::sleep(Duration::from_millis(400 << n));
                    }
                }
                other => return other,
            }
        }
        unreachable!()
    }
}
impl<A: Api> Api for Reads<A> {
    fn get(&self, id: &str) -> Result<Value> {
        self.retry(|| self.api.get(id))
    }
    fn list(&self, offset: u64) -> Result<Value> {
        self.retry(|| self.api.list(offset))
    }
    fn update(&self, item: &Value) -> Result<()> {
        self.api.update(item)
    }
    fn upload(&self, _: &Picture, _: bool) -> Result<String> {
        bail!("no batch uploads")
    }
    fn add(&self, _: &Value) -> Result<String> {
        bail!("no batch creation")
    }
}

pub struct BatchSession {
    reads: Reads<Wechat>,
    app: String,
}
impl BatchSession {
    pub fn connect(account: &str, retries: u8) -> Result<Self> {
        ensure!(retries <= 3, "at most 3 retries");
        let (api, app) = Wechat::connect(account)?;
        Ok(Self {
            reads: Reads {
                api,
                limit: retries,
                retried: Cell::new(0),
            },
            app,
        })
    }
    pub fn retries(&self) -> usize {
        self.reads.retried.get()
    }
    pub fn sync(
        &self,
        plan: &Plan,
        workspace: &Path,
        witness: &str,
        revision: Option<&str>,
    ) -> Result<SyncReport> {
        sync::run(
            &self.reads,
            plan,
            workspace,
            &self.app,
            witness,
            revision,
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_backoff_skips_permanent_errors() {
        let r = Reads {
            api: (),
            limit: 2,
            retried: Cell::new(0),
        };
        assert!(r.retry::<()>(|| bail!("permission denied")).is_err());
        assert_eq!(r.retried.get(), 0);
        let mut n = 0;
        r.retry(|| {
            n += 1;
            if n < 3 {
                bail!(api::Transient)
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(n, 3);
        assert!(r.retry::<()>(|| bail!(api::Transient)).is_err());
        assert_eq!(r.retried.get(), 4);
    }
}

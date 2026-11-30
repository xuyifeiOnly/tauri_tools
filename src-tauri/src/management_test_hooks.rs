//! Compile-time-only deterministic scheduling. Never linked into production.
#[derive(Default)]
pub(crate) struct Pause {
    pub entered: tokio::sync::Notify,
    pub release: tokio::sync::Notify,
}
impl Pause {
    pub async fn wait(&self) {
        self.entered.notify_one();
        self.release.notified().await;
    }
}
#[derive(Default)]
pub(crate) struct BlockingPause {
    pub entered: tokio::sync::Notify,
    release: std::sync::Mutex<bool>,
    condition: std::sync::Condvar,
}
impl BlockingPause {
    pub fn wait(&self) {
        self.entered.notify_one();
        let mut release = self.release.lock().unwrap();
        while !*release {
            release = self.condition.wait(release).unwrap();
        }
    }
    pub fn resume(&self) {
        *self.release.lock().unwrap() = true;
        self.condition.notify_all();
    }
}

use tokio::sync::watch;

#[derive(Clone, Copy, Default, PartialEq)]
enum Status {
    #[default]
    Loading,
    Ready,
    Failed,
}

#[derive(Default)]
pub struct Readiness(watch::Sender<Status>);

impl Readiness {
    pub fn loading(&self) {
        self.0.send_replace(Status::Loading);
    }

    pub fn report(&self, ready: bool) {
        self.0
            .send_replace(if ready { Status::Ready } else { Status::Failed });
    }

    pub fn is_ready(&self) -> bool {
        *self.0.borrow() == Status::Ready
    }

    pub async fn wait(&self) {
        let mut state = self.0.subscribe();
        let _ = state.wait_for(|status| *status != Status::Loading).await;
    }

    pub fn begin_retry(&self) -> bool {
        self.transition(Status::Failed, Status::Loading)
    }

    // Only the current shortcut may mark an unresponsive window for reloading.
    pub fn check_after_wait(&self) -> Result<(), &'static str> {
        if self.transition(Status::Loading, Status::Failed) {
            Err("初始化超时")
        } else if self.is_ready() {
            Ok(())
        } else {
            Err("初始化失败")
        }
    }

    fn transition(&self, from: Status, to: Status) -> bool {
        self.0.send_if_modified(|state| {
            if *state != from {
                return false;
            }
            *state = to;
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_failed_windows_reload_once_per_shortcut() {
        let window = Readiness::default();
        assert!(!window.begin_retry());
        window.report(false);
        window.wait().await;
        assert_eq!(window.check_after_wait(), Err("初始化失败"));
        assert!(window.begin_retry());
        assert!(!window.begin_retry());
        window.report(true);
        window.wait().await;
        assert!(window.check_after_wait().is_ok());
        assert!(!window.begin_retry());
    }

    #[test]
    fn late_readiness_recovers_without_a_redundant_reload() {
        let window = Readiness::default();
        assert_eq!(window.check_after_wait(), Err("初始化超时"));
        window.report(true);
        assert!(!window.begin_retry());
        assert!(window.is_ready());
        window.loading();
        assert!(!window.is_ready());
        assert_eq!(window.check_after_wait(), Err("初始化超时"));
        assert!(window.begin_retry());
    }
}

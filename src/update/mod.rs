mod install;
mod release;

use install::Installation;
pub use release::{Release, Version};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub enum State {
    Idle,
    Available(Release),
    Installing(Version),
    Ready(Version),
    Failed(String),
}

type Check = Receiver<Option<Release>>;
type Install = Receiver<anyhow::Result<()>>;

pub struct Updater {
    installation: Option<Installation>,
    state: State,
    last_check: Instant,
    check: Option<Check>,
    install: Option<Install>,
}

impl Updater {
    pub fn start() -> Self {
        let installation = Installation::current();
        let mut updater = Self {
            installation,
            state: State::Idle,
            last_check: Instant::now(),
            check: None,
            install: None,
        };
        updater.check();
        updater
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn poll(&mut self) {
        if let Some(found) = self.check.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.check = None;
            if let Some(release) = found {
                self.state = State::Available(release);
            }
        }
        if let Some(result) = self.install.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.install = None;
            self.state = match (result, &self.state) {
                (Ok(()), State::Installing(version)) => State::Ready(*version),
                (Ok(()), _) => State::Idle,
                (Err(e), _) => State::Failed(format!("Cannot update: {e:#}")),
            };
        }
        let idle = matches!(self.state, State::Idle) && self.check.is_none();
        if idle && self.last_check.elapsed() > CHECK_INTERVAL {
            self.check();
        }
    }

    pub fn install(&mut self) {
        let (Some(installation), State::Available(release)) = (&self.installation, &self.state)
        else {
            return;
        };
        let (installation, release) = (installation.clone(), release.clone());
        self.state = State::Installing(release.version);
        let (tx, rx) = channel();
        self.install = Some(rx);
        std::thread::spawn(move || tx.send(installation.install(&release)));
    }

    pub fn dismiss(&mut self) {
        self.state = State::Idle;
    }

    pub fn restart(&mut self) -> bool {
        let Some(installation) = &self.installation else { return false };
        match installation.start_after_exit() {
            Ok(()) => true,
            Err(e) => {
                self.state = State::Failed(format!("Cannot restart: {e:#}"));
                false
            }
        }
    }

    fn check(&mut self) {
        self.last_check = Instant::now();
        let Some(installation) = self.installation.clone() else { return };
        let (tx, rx) = channel();
        self.check = Some(rx);
        std::thread::spawn(move || {
            installation.clean_up();
            tx.send(release::newer().ok().flatten())
        });
    }
}

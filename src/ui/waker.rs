use eframe::egui::Context;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

const LISTEN_INTERVAL: Duration = Duration::from_millis(50);

pub struct Waker {
    resting: Arc<AtomicBool>,
}

impl Waker {
    pub fn start(ctx: Context, heard_sound: impl Fn() -> bool + Send + 'static) -> Self {
        let resting = Arc::new(AtomicBool::new(false));
        let window = Arc::downgrade(&resting);
        std::thread::spawn(move || {
            while let Some(resting) = window.upgrade() {
                if heard_sound() && resting.swap(false, Relaxed) {
                    ctx.request_repaint();
                }
                drop(resting);
                std::thread::sleep(LISTEN_INTERVAL);
            }
        });
        Self { resting }
    }

    pub fn set_resting(&self, resting: bool) {
        self.resting.store(resting, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn sound_wakes_a_resting_window_once() {
        let ctx = Context::default();
        let repaints = Arc::new(AtomicUsize::new(0));
        let counter = repaints.clone();
        ctx.set_request_repaint_callback(move |_| {
            counter.fetch_add(1, Relaxed);
        });
        let waker = Waker::start(ctx, || true);
        std::thread::sleep(LISTEN_INTERVAL * 2);
        assert_eq!(repaints.load(Relaxed), 0);
        waker.set_resting(true);
        std::thread::sleep(LISTEN_INTERVAL * 6);
        assert_eq!(repaints.load(Relaxed), 1);
    }
}

//! Logger that writes to a daily file and keeps recent lines for the in-app viewer.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::Mutex;

pub struct Line {
    pub time: chrono::DateTime<chrono::Local>,
    pub level: log::Level,
    pub text: String,
}

struct Logger {
    file: Mutex<Option<std::fs::File>>,
}

static RECENT: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());
const MAX_RECENT: usize = 500;

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || m.target().starts_with("nebula")
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) || !(r.target().starts_with("nebula") || r.level() <= log::Level::Warn) {
            return;
        }
        let now = chrono::Local::now();
        let text = r.args().to_string();
        if let Some(f) = self.file.lock().unwrap().as_mut() {
            let _ = writeln!(f, "{} [{}] {}", now.format("%H:%M:%S%.3f"), r.level(), text);
        }
        let mut recent = RECENT.lock().unwrap();
        if recent.len() >= MAX_RECENT {
            recent.pop_front();
        }
        recent.push_back(Line { time: now, level: r.level(), text });
    }

    fn flush(&self) {
        if let Some(f) = self.file.lock().unwrap().as_mut() {
            let _ = f.flush();
        }
    }
}

pub fn init() {
    let dir = &crate::paths::get().logs;
    let path = dir.join(format!("nebula-{}.log", chrono::Local::now().format("%Y-%m-%d")));
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
    let logger = Box::leak(Box::new(Logger { file: Mutex::new(file) }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}

pub fn with_recent<R>(f: impl FnOnce(&VecDeque<Line>) -> R) -> R {
    f(&RECENT.lock().unwrap())
}

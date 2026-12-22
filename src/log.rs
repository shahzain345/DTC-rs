use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use time::macros::format_description;
use time::OffsetDateTime;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Success => "OK",
            Level::Warn => "WARN",
            Level::Error => "ERR",
        }
    }

    pub fn padded_label(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Success => "OK  ",
            Level::Warn => "WARN",
            Level::Error => "ERR ",
        }
    }
}

#[derive(Clone)]
pub struct Entry {
    pub time: String,
    pub level: Level,
    pub message: String,
}

#[derive(Default)]
struct Buffer {
    entries: VecDeque<Entry>,
    evicted: usize,
}

#[derive(Clone)]
pub struct Logger {
    buffer: Arc<Mutex<Buffer>>,
    capacity: usize,
}

impl Logger {
    pub fn new() -> Self {
        Self {
            buffer: Arc::new(Mutex::new(Buffer::default())),
            capacity: 2000,
        }
    }

    pub fn log(&self, level: Level, message: impl Into<String>) {
        let fmt = format_description!("[hour]:[minute]:[second]");
        let now = OffsetDateTime::now_local()
            .unwrap_or_else(|_| OffsetDateTime::now_utc())
            .format(fmt)
            .unwrap_or_default();
        let entry = Entry {
            time: now,
            level,
            message: message.into(),
        };
        let mut buf = self.buffer.lock().unwrap();
        if buf.entries.len() >= self.capacity {
            buf.entries.pop_front();
            buf.evicted += 1;
        }
        buf.entries.push_back(entry);
    }

    pub fn info(&self, m: impl Into<String>) {
        self.log(Level::Info, m);
    }
    pub fn success(&self, m: impl Into<String>) {
        self.log(Level::Success, m);
    }
    pub fn warn(&self, m: impl Into<String>) {
        self.log(Level::Warn, m);
    }
    pub fn error(&self, m: impl Into<String>) {
        self.log(Level::Error, m);
    }

    pub fn retained(&self) -> Range<usize> {
        let buf = self.buffer.lock().unwrap();
        buf.evicted..buf.evicted + buf.entries.len()
    }

    pub fn entry(&self, seq: usize) -> Option<Entry> {
        let buf = self.buffer.lock().unwrap();
        buf.entries.get(seq.checked_sub(buf.evicted)?).cloned()
    }

    pub fn tail(&self, n: usize) -> Vec<Entry> {
        let buf = self.buffer.lock().unwrap();
        buf.entries
            .iter()
            .skip(buf.entries.len().saturating_sub(n))
            .cloned()
            .collect()
    }
}

impl Default for Logger {
    fn default() -> Self {
        Self::new()
    }
}

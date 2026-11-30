//! One reader of stdin for the whole process.
//!
//! `record` waits for Enter while capturing, and `--label` then asks
//! questions. Both read lines from here, so a watcher left over from the
//! capture cannot swallow the first answer.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static LINES: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();

fn lines() -> &'static Mutex<Receiver<String>> {
    LINES.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let stdin = std::io::stdin();
            loop {
                let mut line = String::new();
                match stdin.read_line(&mut line) {
                    // End of input: dropping the sender tells readers.
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if tx
                            .send(line.trim_end_matches(['\n', '\r']).to_string())
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
        });
        Mutex::new(rx)
    })
}

#[cfg_attr(not(feature = "live"), allow(dead_code))]
pub enum Wait {
    Line,
    Timeout,
    Closed,
}

/// Wait up to `d` for a line.
#[cfg_attr(not(feature = "live"), allow(dead_code))]
pub fn line_within(d: Duration) -> Wait {
    match lines().lock().unwrap().recv_timeout(d) {
        Ok(_) => Wait::Line,
        Err(RecvTimeoutError::Timeout) => Wait::Timeout,
        Err(RecvTimeoutError::Disconnected) => Wait::Closed,
    }
}

/// The next line, or `None` at end of input.
pub fn read_line() -> Option<String> {
    lines().lock().unwrap().recv().ok()
}

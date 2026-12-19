use std::io;
use std::time::Duration;

use super::{Wake, drain, pollfd};

const POSTED: u8 = 1;

/// Wakes one waiting thread as soon as new input is posted. A post made while
/// nobody waits is kept, so the next wait returns at once.
pub(crate) struct InputSignal(Wake);

impl InputSignal {
    pub(crate) const fn new() -> Self {
        Self(Wake::new())
    }

    pub(crate) fn post(&self) {
        self.0.post(POSTED);
    }

    /// True when input ended the wait, false when the time ran out. A signal
    /// handler can also end it early, which counts as the time running out.
    pub(crate) fn wait(&self, timeout: Duration) -> io::Result<bool> {
        let mut fds = [pollfd(self.0.fd()?)];
        let limit = libc::timespec {
            tv_sec: libc::time_t::try_from(timeout.as_secs()).unwrap_or(libc::time_t::MAX),
            tv_nsec: timeout.subsec_nanos() as libc::c_long,
        };
        // SAFETY: fds ve limit çağrı boyunca yaşar; sinyal maskesi değiştirilmez.
        let ready = unsafe { libc::ppoll(fds.as_mut_ptr(), 1, &limit, std::ptr::null()) };
        if ready < 0 {
            let err = io::Error::last_os_error();
            return match err.kind() {
                io::ErrorKind::Interrupted => Ok(false),
                _ => Err(err),
            };
        }
        if ready == 0 {
            return Ok(false);
        }
        drain(fds[0].fd);
        self.0.take();
        Ok(true)
    }
}

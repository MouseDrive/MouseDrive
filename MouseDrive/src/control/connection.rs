use crate::output::{OutputBackend, OutputFrame, WriteHealth};
use crate::setup::{OpenError, OpenErrorKind, SetupReport};
use crate::status::Connection;

use super::io::ControlIo;

pub(crate) const SETUP_RETRY_MS: f64 = 2000.0;
pub(crate) const LOST_RETRY_MS: f64 = 1000.0;
pub(crate) const LOST_GIVE_UP_MS: f64 = 15_000.0;
/// Failed writes must last this long as well, because fast mouse movement makes
/// many ticks in a short time.
const LOST_AFTER_MS: f64 = 100.0;
/// Unchanged values are still repeated this often: a program that opens the
/// device sees centred axes, so half throttle and brake, until a report comes.
const REPEAT_MS: f64 = 20.0;

pub(crate) struct ConnectionManager {
    backend: Option<Box<dyn OutputBackend>>,
    connection: Connection,
    report: SetupReport,
    report_seq: u64,
    setup_failures: bool,
    backend_desc: Option<String>,
    writes: WriteHealth,
    failing_since_ms: Option<f64>,
    /// Time of the last write, or nothing when it failed.
    written_ms: Option<f64>,
    reconnects: u32,
    connected_once: bool,
    next_retry_ms: f64,
    lost_since_ms: Option<f64>,
    events_seen: Option<(u64, u64)>,
    device_id: u32,
    buttons_required: i32,
    clutch_required: bool,
    handbrake_required: bool,
}

impl ConnectionManager {
    pub(crate) fn new(
        device_id: u32,
        buttons_required: i32,
        clutch_required: bool,
        handbrake_required: bool,
    ) -> Self {
        Self {
            backend: None,
            connection: Connection::SetupRequired,
            report: SetupReport::default(),
            report_seq: 0,
            setup_failures: false,
            backend_desc: None,
            writes: WriteHealth::default(),
            failing_since_ms: None,
            written_ms: None,
            reconnects: 0,
            connected_once: false,
            next_retry_ms: 0.0,
            lost_since_ms: None,
            events_seen: None,
            device_id,
            buttons_required,
            clutch_required,
            handbrake_required,
        }
    }

    pub(crate) fn connection(&self) -> Connection {
        self.connection
    }

    pub(crate) fn report(&self) -> &SetupReport {
        &self.report
    }

    pub(crate) fn report_seq(&self) -> u64 {
        self.report_seq
    }

    pub(crate) fn setup_failures(&self) -> bool {
        self.connection == Connection::Connected && self.setup_failures
    }

    pub(crate) fn backend_desc(&self) -> Option<String> {
        self.backend_desc.clone()
    }

    pub(crate) fn writes(&self) -> WriteHealth {
        self.writes
    }

    pub(crate) fn reconnects(&self) -> u32 {
        self.reconnects
    }

    pub(crate) fn retry_in_ms(&self, now_ms: f64) -> Option<f64> {
        self.backend
            .is_none()
            .then(|| (self.next_retry_ms - now_ms).max(0.0))
    }

    pub(crate) fn set_target(
        &mut self,
        device_id: u32,
        buttons_required: i32,
        clutch_required: bool,
        handbrake_required: bool,
        now_ms: f64,
    ) {
        let axes_changed = clutch_required != self.clutch_required
            || handbrake_required != self.handbrake_required;
        let rebuild_for_axes = axes_changed
            && self
                .backend
                .as_ref()
                .is_some_and(|backend| backend.rebuilds_for_axes());
        if device_id != self.device_id || rebuild_for_axes {
            self.device_id = device_id;
            self.buttons_required = buttons_required;
            self.clutch_required = clutch_required;
            self.handbrake_required = handbrake_required;
            self.reconnect_now(now_ms);
            return;
        }
        if buttons_required != self.buttons_required || axes_changed {
            self.buttons_required = buttons_required;
            self.clutch_required = clutch_required;
            self.handbrake_required = handbrake_required;
            let report = SetupReport {
                buttons_required,
                clutch_required,
                handbrake_required,
                ..self.report.clone()
            };
            self.set_report(report);
        }
    }

    pub(crate) fn recheck(&mut self, now_ms: f64) {
        if self.keeps_device() {
            self.report_seq += 1;
            return;
        }
        self.reconnect_now(now_ms);
    }

    fn keeps_device(&self) -> bool {
        self.connection == Connection::Connected
            && self.writes.consecutive_failures == 0
            && self
                .backend
                .as_ref()
                .is_some_and(|backend| backend.survives_reconnect())
    }

    pub(crate) fn reconnect_now(&mut self, now_ms: f64) {
        self.drop_backend();
        self.connection = Connection::SetupRequired;
        self.lost_since_ms = None;
        self.next_retry_ms = now_ms;
    }

    pub(crate) fn poll(&mut self, now_ms: f64, io: &mut impl ControlIo) {
        let events = io.device_events();
        let prev = self.events_seen.replace(events).unwrap_or(events);
        if events.0 != prev.0 && self.backend.is_some() {
            self.mark_lost(now_ms);
        }
        if events.1 != prev.1 && self.backend.is_none() {
            self.next_retry_ms = now_ms;
        }
        if self.backend.is_none() && now_ms >= self.next_retry_ms {
            self.attempt(now_ms, io);
        }
    }

    pub(crate) fn write(&mut self, frame: &OutputFrame, now_ms: f64) {
        let Some(backend) = self.backend.as_mut() else {
            return;
        };
        let recent = self.written_ms.is_some_and(|at| now_ms - at < REPEAT_MS);
        if recent && backend.shows(frame) {
            return;
        }
        let result = backend.write(frame);
        self.written_ms = result.is_ok().then_some(now_ms);
        self.writes.record(result);
        if self.writes.consecutive_failures == 0 {
            self.failing_since_ms = None;
            return;
        }
        let since = *self.failing_since_ms.get_or_insert(now_ms);
        if self.writes.is_lost() && now_ms - since >= LOST_AFTER_MS {
            self.mark_lost(now_ms);
        }
    }

    fn attempt(&mut self, now_ms: f64, io: &mut impl ControlIo) {
        let (report, backend) = io.connect(
            self.device_id,
            self.buttons_required,
            self.clutch_required,
            self.handbrake_required,
        );
        self.set_report(report);
        match backend {
            Some(backend) => self.on_connected(backend),
            None => self.on_failed(now_ms),
        }
    }

    fn on_connected(&mut self, backend: Box<dyn OutputBackend>) {
        if self.connected_once {
            self.reconnects += 1;
        }
        self.connected_once = true;
        self.backend_desc = Some(backend.describe());
        self.backend = Some(backend);
        self.connection = Connection::Connected;
        self.lost_since_ms = None;
        self.writes.consecutive_failures = 0;
    }

    fn on_failed(&mut self, now_ms: f64) {
        let still_lost = self
            .lost_since_ms
            .is_some_and(|since| now_ms - since < LOST_GIVE_UP_MS);
        self.connection = if self.report.is_busy() {
            Connection::Busy
        } else if still_lost {
            Connection::Lost
        } else {
            Connection::SetupRequired
        };
        let delay = if still_lost {
            LOST_RETRY_MS
        } else {
            SETUP_RETRY_MS
        };
        self.next_retry_ms = now_ms + delay;
    }

    fn mark_lost(&mut self, now_ms: f64) {
        crate::log::warn("çıkış bağlantısı koptu; yeniden denenecek");
        self.drop_backend();
        self.connection = Connection::Lost;
        self.lost_since_ms = Some(now_ms);
        self.next_retry_ms = now_ms + LOST_RETRY_MS;
        self.writes.consecutive_failures = 0;
    }

    fn drop_backend(&mut self) {
        self.backend = None;
        self.backend_desc = None;
        self.failing_since_ms = None;
        self.written_ms = None;
    }

    fn set_report(&mut self, report: SetupReport) {
        if report == self.report {
            return;
        }
        if report.open_error != self.report.open_error
            && let Some(error) = &report.open_error
        {
            log_open_error(error);
        }
        self.setup_failures = report.has_failures();
        self.report = report;
        self.report_seq += 1;
    }
}

fn log_open_error(error: &OpenError) {
    let line = format!(
        "sanal direksiyon oluşturulamadı ({}): {}",
        error.kind.log_label(),
        error.message
    );
    if error.kind == OpenErrorKind::Other {
        crate::log::error(&line);
    } else {
        crate::log::warn(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::MockBackend;

    fn failing_since(start_ms: f64) -> ConnectionManager {
        let mut conn = ConnectionManager::new(1, 0, false, false);
        conn.on_connected(Box::new(MockBackend {
            fail_next: u32::MAX,
            ..MockBackend::default()
        }));
        conn.write(&OutputFrame::NEUTRAL, start_ms);
        conn
    }

    /// Time from the first failed write until the output counts as lost.
    fn lost_after_ms(tick_ms: f64) -> f64 {
        let mut conn = failing_since(0.0);
        let mut now_ms = 0.0;
        while conn.connection() == Connection::Connected {
            now_ms += tick_ms;
            conn.write(&OutputFrame::NEUTRAL, now_ms);
        }
        now_ms
    }

    #[test]
    fn faster_ticks_do_not_shorten_the_time_until_the_output_is_lost() {
        for tick_ms in [0.5, 1.0, 2.0, 4.0] {
            let lost = lost_after_ms(tick_ms);
            assert!((96.0..=104.0).contains(&lost), "{tick_ms} ms ticks: {lost}");
        }
        // Slow loops still need the same number of failed writes.
        assert_eq!(lost_after_ms(20.0), 480.0);
    }

    fn connected(backend: MockBackend) -> ConnectionManager {
        let mut conn = ConnectionManager::new(1, 0, false, false);
        conn.on_connected(Box::new(backend));
        conn
    }

    #[test]
    fn unchanged_values_are_repeated_at_a_slow_rate() {
        for tick_ms in [0.5, 1.0, 4.0] {
            let mut conn = connected(MockBackend::default());
            for tick in 0..(1000.0 / tick_ms) as u32 {
                conn.write(&OutputFrame::NEUTRAL, f64::from(tick) * tick_ms);
            }
            assert_eq!(conn.writes().ok_writes, 50, "{tick_ms} ms ticks");
        }
        // A loop slower than the repeat time still writes on every tick.
        let mut conn = connected(MockBackend::default());
        (0..10).for_each(|tick| conn.write(&OutputFrame::NEUTRAL, f64::from(tick) * 20.0));
        assert_eq!(conn.writes().ok_writes, 10);
    }

    #[test]
    fn changed_values_and_retries_are_written_at_once() {
        let mut conn = connected(MockBackend::default());
        for tick in 0..10u32 {
            let steering = f64::from(tick % 2) * 0.1;
            let frame = OutputFrame {
                steering,
                ..OutputFrame::NEUTRAL
            };
            conn.write(&frame, f64::from(tick) * 0.5);
        }
        assert_eq!(conn.writes().ok_writes, 10);

        let mut conn = connected(MockBackend {
            fail_next: 3,
            ..MockBackend::default()
        });
        (0..5).for_each(|tick| conn.write(&OutputFrame::NEUTRAL, f64::from(tick)));
        let writes = conn.writes();
        assert_eq!((writes.failed_writes, writes.ok_writes), (3, 1));
    }

    #[test]
    fn a_new_device_gets_the_values_even_when_they_did_not_change() {
        let mut conn = connected(MockBackend::default());
        conn.write(&OutputFrame::NEUTRAL, 0.0);
        conn.reconnect_now(1.0);
        conn.on_connected(Box::new(MockBackend::default()));
        conn.write(&OutputFrame::NEUTRAL, 2.0);
        assert_eq!(conn.writes().ok_writes, 2);
    }

    #[test]
    fn a_new_connection_does_not_inherit_the_old_failure_time() {
        let mut conn = failing_since(0.0);
        conn.reconnect_now(50.0);
        conn.on_connected(Box::new(MockBackend {
            fail_next: u32::MAX,
            ..MockBackend::default()
        }));
        for tick in 0..=60 {
            conn.write(&OutputFrame::NEUTRAL, 200.0 + f64::from(tick));
        }
        assert_eq!(conn.connection(), Connection::Connected);
    }
}

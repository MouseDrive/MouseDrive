//! Read only the public ACC shared-memory page prefixes, on the control thread.
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::{
    FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
};
use windows::core::HSTRING;

const LIVE: u32 = 2;
const STALE_MS: f64 = 250.;
const RETRY_MS: f64 = 500.;

struct View<const WORDS: usize>(MEMORY_MAPPED_VIEW_ADDRESS);

impl<const WORDS: usize> View<WORDS> {
    fn open(name: &str) -> Option<Self> {
        let name = HSTRING::from(name);
        // SAFETY: the string lives through OpenFileMappingW. The read-only
        // view has its own lifetime, independent of the temporary handle.
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ.0, false, &name).ok()?;
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size_of::<[u32; WORDS]>());
            let _ = CloseHandle(handle);
            if view.Value.is_null() {
                None
            } else {
                Some(Self(view))
            }
        }
    }

    fn word(&self, index: usize) -> u32 {
        assert!(index < WORDS);
        // SAFETY: the page-aligned view covers WORDS words until Drop. No
        // reference into the external producer's mutable data is retained.
        unsafe { self.0.Value.cast::<u32>().add(index).read_volatile() }
    }
}

impl<const WORDS: usize> Drop for View<WORDS> {
    fn drop(&mut self) {
        // SAFETY: sole owner of this successful mapping.
        unsafe {
            let _ = UnmapViewOfFile(self.0);
        }
    }
}

struct Pages {
    physics: View<8>,
    graphics: View<2>,
}

impl Pages {
    fn open(physics: &str, graphics: &str) -> Option<Self> {
        Some(Self {
            physics: View::open(physics)?,
            graphics: View::open(graphics)?,
        })
    }

    fn sample(&self) -> Option<(u32, f64)> {
        // packetId, gas, brake, fuel, gear, rpm, steerAngle, speedKmh.
        for _ in 0..2 {
            let id = self.physics.word(0);
            let kmh = f32::from_bits(self.physics.word(7));
            if self.graphics.word(1) != LIVE || !(0.0..=500.0).contains(&kmh) {
                return None;
            }
            if id == self.physics.word(0) {
                return Some((id, f64::from(kmh)));
            }
        }
        None
    }
}

#[derive(Default)]
pub(crate) struct Reader {
    pages: Option<Pages>,
    last_id: Option<u32>,
    changed_ms: f64,
    speed: Option<f64>,
    retry_ms: f64,
}

impl Reader {
    pub fn poll(&mut self, enabled: bool, now_ms: f64) -> Option<f64> {
        let was_live = self.speed.is_some();
        let speed = self.poll_with(enabled, now_ms, || {
            Pages::open(r"Local\acpmf_physics", r"Local\acpmf_graphics")
        });
        if was_live != speed.is_some() {
            crate::log::info(if speed.is_some() {
                "ACC hız verisi etkin"
            } else {
                "ACC hız desteği devre dışı"
            });
        }
        speed
    }

    fn poll_with(
        &mut self,
        enabled: bool,
        now_ms: f64,
        open: impl FnOnce() -> Option<Pages>,
    ) -> Option<f64> {
        if !enabled {
            *self = Self::default();
            return None;
        }
        if self.pages.is_none() {
            if now_ms < self.retry_ms {
                return None;
            }
            self.pages = open();
        }
        if let Some((id, speed)) = self.pages.as_ref().and_then(Pages::sample) {
            if self.last_id != Some(id) {
                // A single snapshot can belong to an abandoned mapping.
                self.speed = self.last_id.map(|_| speed);
                self.last_id = Some(id);
                self.changed_ms = now_ms;
                return self.speed;
            }
            if now_ms - self.changed_ms < STALE_MS {
                return self.speed;
            }
        }
        // Release both views so a restarted game can create fresh pages.
        *self = Self {
            retry_ms: now_ms + RETRY_MS,
            ..Self::default()
        };
        None
    }
}

#[cfg(test)]
mod tests;

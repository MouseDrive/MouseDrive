use super::*;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_WRITE, PAGE_READWRITE};

// Only create synthetic, process-specific pages. Never write to a game page.
struct Producer {
    name: String,
    view: View<8>,
    handle: HANDLE,
}

impl Drop for Producer {
    fn drop(&mut self) {
        // SAFETY: keep the only named handle alive until the producer exits.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

impl Producer {
    fn new(label: &str) -> Self {
        let name = format!(r"Local\MouseDriveTest-{}-{label}", std::process::id());
        let wide = HSTRING::from(&name);
        // SAFETY: new 32-byte page backed by the paging file, private test name.
        let (view, handle) = unsafe {
            let handle =
                CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 32, &wide)
                    .unwrap();
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);
            let view = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, 32);
            assert!(!view.Value.is_null());
            (View(view), handle)
        };
        Self { name, view, handle }
    }

    fn set(&mut self, index: usize, value: u32) {
        assert!(index < 8);
        // SAFETY: the synthetic page is writable, aligned and 8 words long.
        unsafe {
            self.view
                .0
                .Value
                .cast::<u32>()
                .add(index)
                .write_volatile(value)
        };
    }
}

#[test]
fn live_packets_freeze_reconnect_and_disable() {
    let mut physics = Producer::new("physics");
    let mut graphics = Producer::new("graphics");
    let mut reader = Reader::default();
    let open = || Pages::open(&physics.name, &graphics.name);
    assert_eq!(reader.poll_with(true, 0., || None), None);
    assert_eq!(reader.poll_with(true, 499., || panic!("early retry")), None);
    let pages = open().unwrap();
    graphics.set(1, 2);
    physics.set(7, 180_f32.to_bits());
    physics.set(0, u32::MAX);
    assert_eq!(reader.poll_with(true, 500., || Some(pages)), None);
    physics.set(0, 0);
    assert_eq!(reader.poll_with(true, 504., || unreachable!()), Some(180.));
    assert_eq!(reader.poll_with(true, 753., || unreachable!()), Some(180.));
    assert_eq!(reader.poll_with(true, 754., || unreachable!()), None);
    assert!(reader.pages.is_none());
    assert_eq!(
        reader.poll_with(true, 1254., || Pages::open(&physics.name, &graphics.name)),
        None
    );
    physics.set(0, 1);
    assert_eq!(reader.poll_with(true, 1258., || unreachable!()), Some(180.));
    graphics.set(1, 3);
    assert_eq!(reader.poll_with(true, 1262., || unreachable!()), None);
    assert!(reader.pages.is_none());
    graphics.set(1, 2);
    assert_eq!(
        reader.poll_with(true, 1762., || Pages::open(&physics.name, &graphics.name)),
        None
    );
    physics.set(0, 2);
    assert_eq!(reader.poll_with(true, 1766., || unreachable!()), Some(180.));
    assert_eq!(reader.poll_with(false, 1770., || unreachable!()), None);
    assert!(reader.pages.is_none());
}

#[test]
fn excludes_menus_replay_pause_and_invalid_speeds() {
    let mut physics = Producer::new("invalid-physics");
    let mut graphics = Producer::new("invalid-graphics");
    let pages = Pages::open(&physics.name, &graphics.name).unwrap();
    for status in [0, 1, 3, 42] {
        graphics.set(1, status);
        assert_eq!(pages.sample(), None);
    }
    graphics.set(1, 2);
    for speed in [-1., 501., f32::NAN, f32::INFINITY] {
        physics.set(7, speed.to_bits());
        assert_eq!(pages.sample(), None);
    }
    physics.set(7, 0);
    assert_eq!(pages.sample(), Some((0, 0.)));
}

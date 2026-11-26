#![deny(unsafe_code)]

use std::io;
use std::path::PathBuf;

use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode,
    UinputAbsSetup,
};

use crate::output::{AxisRange, AxisRanges, OutputBackend, OutputFrame, WriteError};
use crate::setup::{AxisCaps, DeviceState, OpenError, OpenErrorKind, SetupReport};

pub const UINPUT_PATH: &str = "/dev/uinput";
pub const DEVICE_NAME: &str = "MouseDrive Virtual Wheel";
const BUTTON_COUNT: u16 = 8;
const FIRST_BUTTON: u16 = KeyCode::BTN_TRIGGER.0;
const MAX_AXES: usize = 5;
const MAX_EVENTS: usize = MAX_AXES + BUTTON_COUNT as usize;
const RANGES: AxisRanges = AxisRanges {
    steering: AxisRange::DEFAULT,
    throttle: AxisRange::DEFAULT,
    brake: AxisRange::DEFAULT,
    clutch: AxisRange::DEFAULT,
    handbrake: AxisRange::DEFAULT,
};

pub fn device_events() -> (u64, u64) {
    (0, 0)
}

pub fn probe(
    device_id: u32,
    buttons_required: i32,
    clutch_required: bool,
    handbrake_required: bool,
) -> (SetupReport, Option<UinputDevice>) {
    let mut report = SetupReport {
        device_id,
        buttons_required,
        clutch_required,
        handbrake_required,
        ..SetupReport::default()
    };
    match UinputDevice::create(clutch_required, handbrake_required) {
        Ok(device) => {
            report.dll_path = Some(PathBuf::from(UINPUT_PATH));
            report.driver_enabled = Some(true);
            report.device_state = Some(DeviceState::Free);
            report.axes = Some(AxisCaps {
                x: true,
                y: true,
                rz: true,
                z: clutch_required,
                rx: handbrake_required,
            });
            report.buttons = Some(i32::from(BUTTON_COUNT));
            report.acquired = true;
            report.device_node = device.node.clone();
            (report, Some(device))
        }
        Err(e) => {
            apply_error(&mut report, &e);
            (report, None)
        }
    }
}

fn classify(e: &io::Error) -> OpenErrorKind {
    match e.raw_os_error() {
        Some(libc::ENOENT | libc::ENODEV | libc::ENXIO) => OpenErrorKind::ModuleMissing,
        Some(libc::EACCES | libc::EPERM) => OpenErrorKind::Permission,
        Some(libc::EROFS) => OpenErrorKind::ReadOnly,
        Some(_) => OpenErrorKind::Other,
        None => match e.kind() {
            io::ErrorKind::NotFound => OpenErrorKind::ModuleMissing,
            io::ErrorKind::PermissionDenied => OpenErrorKind::Permission,
            io::ErrorKind::ReadOnlyFilesystem => OpenErrorKind::ReadOnly,
            _ => OpenErrorKind::Other,
        },
    }
}

fn apply_error(report: &mut SetupReport, e: &io::Error) {
    let kind = classify(e);
    let message = e.to_string();
    match kind {
        OpenErrorKind::ModuleMissing => {
            report.dll_error = Some(format!("{UINPUT_PATH}: {message}"));
        }
        OpenErrorKind::Permission | OpenErrorKind::ReadOnly => {
            report.dll_path = Some(PathBuf::from(UINPUT_PATH));
            report.driver_enabled = Some(false);
            report.driver_detail = Some(message.clone());
        }
        OpenErrorKind::Other => {
            report.dll_path = Some(PathBuf::from(UINPUT_PATH));
            report.driver_enabled = Some(true);
            report.device_state = Some(DeviceState::Unknown);
        }
    }
    report.open_error = Some(OpenError { kind, message });
}

pub struct UinputDevice {
    device: VirtualDevice,
    node: Option<PathBuf>,
    has_clutch: bool,
    has_handbrake: bool,
}

impl UinputDevice {
    fn create(has_clutch: bool, has_handbrake: bool) -> io::Result<Self> {
        let mut device = build_device(has_clutch, has_handbrake)?;
        let node = device
            .enumerate_dev_nodes_blocking()
            .ok()
            .and_then(|mut nodes| nodes.find_map(Result::ok));
        let (events, len) = frame_events(&OutputFrame::NEUTRAL, has_clutch, has_handbrake);
        if let Err(e) = device.emit(&events[..len]) {
            crate::log::warn(&format!(
                "sanal direksiyonun ilk nötr değeri yazılamadı: {e}"
            ));
        }
        Ok(Self {
            device,
            node,
            has_clutch,
            has_handbrake,
        })
    }
}

fn active_axes(
    has_clutch: bool,
    has_handbrake: bool,
) -> ([(AbsoluteAxisCode, AxisRange); MAX_AXES], usize) {
    let mut axes = [
        (AbsoluteAxisCode::ABS_X, RANGES.steering),
        (AbsoluteAxisCode::ABS_Y, RANGES.throttle),
        (AbsoluteAxisCode::ABS_RZ, RANGES.brake),
        (AbsoluteAxisCode::ABS_Z, RANGES.clutch),
        (AbsoluteAxisCode::ABS_RX, RANGES.handbrake),
    ];
    let mut len = 3;
    if has_clutch {
        axes[len] = (AbsoluteAxisCode::ABS_Z, RANGES.clutch);
        len += 1;
    }
    if has_handbrake {
        axes[len] = (AbsoluteAxisCode::ABS_RX, RANGES.handbrake);
        len += 1;
    }
    (axes, len)
}

fn axis_value(axis: AbsoluteAxisCode, frame: &OutputFrame) -> i32 {
    match axis {
        AbsoluteAxisCode::ABS_X => RANGES.steering.map_signed(frame.steering),
        AbsoluteAxisCode::ABS_Y => RANGES.throttle.map_unit(frame.throttle),
        AbsoluteAxisCode::ABS_RZ => RANGES.brake.map_unit(frame.brake),
        AbsoluteAxisCode::ABS_Z => RANGES.clutch.map_unit(frame.clutch.unwrap_or(0.0)),
        AbsoluteAxisCode::ABS_RX => RANGES.handbrake.map_unit(frame.handbrake.unwrap_or(0.0)),
        _ => 0,
    }
}

fn build_device(has_clutch: bool, has_handbrake: bool) -> io::Result<VirtualDevice> {
    let mut buttons = AttributeSet::<KeyCode>::new();
    for i in 0..BUTTON_COUNT {
        buttons.insert(KeyCode(FIRST_BUTTON + i));
    }
    let mut builder = VirtualDevice::builder()?
        .name(DEVICE_NAME)
        .input_id(InputId::new(BusType::BUS_VIRTUAL, 0, 0, 1))
        .with_keys(&buttons)?;
    let (axes, axis_count) = active_axes(has_clutch, has_handbrake);
    for &(axis, range) in &axes[..axis_count] {
        let neutral = axis_value(axis, &OutputFrame::NEUTRAL);
        let info = AbsInfo::new(neutral, range.min, range.max, 0, 0, 0);
        builder = builder.with_absolute_axis(&UinputAbsSetup::new(axis, info))?;
    }
    builder.build()
}

fn frame_events(
    frame: &OutputFrame,
    has_clutch: bool,
    has_handbrake: bool,
) -> ([InputEvent; MAX_EVENTS], usize) {
    let abs = EventType::ABSOLUTE.0;
    let key = EventType::KEY.0;
    let (axes, axis_count) = active_axes(has_clutch, has_handbrake);
    let total = axis_count + BUTTON_COUNT as usize;
    let mut events = [InputEvent::new(0, 0, 0); MAX_EVENTS];
    for (dst, &(axis, _)) in events[..axis_count].iter_mut().zip(&axes[..axis_count]) {
        *dst = InputEvent::new(abs, axis.0, axis_value(axis, frame));
    }
    for bit in 0..BUTTON_COUNT as usize {
        let down = (frame.buttons >> bit) & 1;
        events[axis_count + bit] = InputEvent::new(key, FIRST_BUTTON + bit as u16, down as i32);
    }
    (events, total)
}

impl OutputBackend for UinputDevice {
    fn write(&mut self, frame: &OutputFrame) -> Result<(), WriteError> {
        let (events, len) = frame_events(frame, self.has_clutch, self.has_handbrake);
        self.device.emit(&events[..len]).map_err(|_| WriteError)
    }

    fn describe(&self) -> String {
        match &self.node {
            Some(node) => format!("uinput: {DEVICE_NAME} ({})", node.display()),
            None => format!("uinput: {DEVICE_NAME}"),
        }
    }

    fn survives_reconnect(&self) -> bool {
        true
    }

    fn rebuilds_for_axes(&self) -> bool {
        true
    }
}

impl Drop for UinputDevice {
    fn drop(&mut self) {
        let _ = self.write(&OutputFrame::NEUTRAL);
    }
}

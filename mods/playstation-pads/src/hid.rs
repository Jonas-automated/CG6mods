//! The HID side: finding the pads, one reader thread for each, and the shared
//! snapshot that `poll` reads. Ported from larp's `gameinput/playstation.rs`
//! (`mod host`), without the adaptive triggers, the touchpad and the pieces
//! tied to larp's internals.
//!
//! A scan thread looks for new pads every [`SCAN`]; each pad has a reader
//! thread that keeps its latest state until the pad goes away and sends the
//! pad the motor speeds the game last asked for. `poll` and `rumble` only
//! touch the shared list, for a moment, and never a device.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use larp_mod_api::{Mod, Pad as PadOut, PadState};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature,
    HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetSerialNumberString, HidP_GetCaps,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED};
use windows_sys::Win32::System::Threading::CreateEventW;

use crate::report::{
    DONGLE, Output, SONY, Sony, dongle_empty, full_press_short_of_end, in_path, mac, parse, path_id, rumble_report,
    serial_mac,
};

/// How often to look for newly connected pads.
const SCAN: Duration = Duration::from_secs(1);

/// A pad in full-report mode sends reports all the time (hundreds a second);
/// this long without one and we ask it whether it is still there. Over
/// Bluetooth Windows can keep the device after the pad is switched off or out
/// of range, and a read then waits for ever.
const QUIET_MS: u32 = 500;

/// The longest a reader waits for a rumble report to go out before it gives up
/// on it and reads on.
const WRITE_MS: u32 = 100;

/// What the settings ask for.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Send the game's vibration to the motors.
    pub rumble: bool,
    /// The light bar colour to set on connect; `None` leaves it alone.
    pub lightbar: Option<[u8; 3]>,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

fn config() -> Config {
    CONFIG.get().copied().unwrap_or(Config {
        rumble: false,
        lightbar: None,
    })
}

struct Open {
    /// Hash of the device path: the same for as long as the pad stays
    /// connected, and across reconnects.
    id: u64,
    path: Vec<u16>,
    /// The pad's Bluetooth address, the same over USB and Bluetooth: one pad
    /// seen through both is opened once.
    mac: Option<[u8; 6]>,
    /// `None` until the first report, and while the pad is silent.
    state: Option<PadState>,
    /// Reports read since the pad connected.
    packet: u32,
    /// The motor speeds (low, high) the game asked for last; the reader sends
    /// them when they change.
    rumble: (u16, u16),
}

/// The open pads, in the order they were found.
static PADS: Mutex<Vec<Open>> = Mutex::new(Vec::new());

fn lock() -> MutexGuard<'static, Vec<Open>> {
    PADS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Paths found to be a pad already open over its other transport, with its
/// address: not opened again on every scan (two feature reports and a log line
/// each time) while that pad stays open.
static TWINS: Mutex<Vec<(Vec<u16>, [u8; 6])>> = Mutex::new(Vec::new());

/// Starts looking for pads. `false` if the scan thread could not be started.
pub fn start(m: Mod, config: Config) -> bool {
    let _ = CONFIG.set(config);
    std::thread::Builder::new()
        .name("PlayStation pad scan".into())
        .spawn(move || {
            loop {
                scan(m);
                std::thread::sleep(SCAN);
            }
        })
        .is_ok()
}

/// Writes the open pads' latest states to `out` (at most its length), oldest
/// connection first, without the pads that are silent or yet to report.
pub fn poll_into(out: &mut [PadOut]) -> usize {
    let pads = lock();
    let mut n = 0;
    for (slot, pad) in out.iter_mut().zip(pads.iter().filter(|p| p.state.is_some())) {
        let Some(state) = pad.state else { continue };
        *slot = PadOut {
            id: pad.id,
            packet: pad.packet,
            state,
        };
        n += 1;
    }
    n
}

/// Asks pad `id` to run its motors at these speeds; its reader sends them with
/// the next report. A pad that went away is ignored.
pub fn set_rumble(id: u64, low: u16, high: u16) {
    if !config().rumble {
        return;
    }
    if let Some(pad) = lock().iter_mut().find(|pad| pad.id == id) {
        pad.rumble = (low, high);
    }
}

/// Windows sizes each report buffer for its top-level HID collection. The
/// calibration and pairing reports use the same feature buffer; an output
/// report is written as long as `output`, 0 when the pad declares none (then
/// it does not rumble).
struct Reports {
    input: Vec<u8>,
    feature: Vec<u8>,
    output: usize,
}

impl Reports {
    fn for_device(handle: HANDLE) -> Option<Self> {
        let mut data = 0;
        // SAFETY: the device is open and the output is writable.
        if !unsafe { HidD_GetPreparsedData(handle, &mut data) } {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        // SAFETY: `data` was obtained above and is released after its last use.
        let status = unsafe { HidP_GetCaps(data, &mut caps) };
        // SAFETY: as above.
        unsafe { HidD_FreePreparsedData(data) };
        if status != HIDP_STATUS_SUCCESS || caps.InputReportByteLength == 0 || caps.FeatureReportByteLength == 0 {
            return None;
        }
        Some(Self {
            input: vec![0; usize::from(caps.InputReportByteLength)],
            feature: vec![0; usize::from(caps.FeatureReportByteLength)],
            output: usize::from(caps.OutputReportByteLength),
        })
    }
}

/// Feature report `id` into `buffer` (its first byte), `false` when the pad did
/// not answer. A round trip to the pad, so over Bluetooth it also tells
/// whether the pad is still there.
fn feature(handle: HANDLE, id: u8, buffer: &mut [u8]) -> bool {
    if buffer.is_empty() {
        return false;
    }
    buffer.fill(0);
    buffer[0] = id;
    // SAFETY: the buffer is as long as we say.
    unsafe { HidD_GetFeature(handle, buffer.as_mut_ptr().cast(), buffer.len() as u32) }
}

/// Asks for the calibration report: it switches a pad on Bluetooth to full
/// reports (DualSense 0x31, DualShock 4 0x11), again after it reconnected;
/// over USB it changes nothing. `false` when the pad did not answer.
fn full_reports(handle: HANDLE, pad: Sony, buffer: &mut [u8]) -> bool {
    feature(handle, pad.full_reports_feature(), buffer)
}

/// The pad's Bluetooth address, `None` when it does not tell: from its pairing
/// report, or for a DualShock 4 on Bluetooth (no pairing report there) from the
/// serial number Windows gives the device.
fn address(handle: HANDLE, pad: Sony, bluetooth: bool, buffer: &mut [u8]) -> Option<[u8; 6]> {
    if pad == Sony::DualShock4 && bluetooth {
        let mut serial = [0u16; 128];
        // SAFETY: the buffer is as long as we say, in bytes.
        let ok = unsafe { HidD_GetSerialNumberString(handle, serial.as_mut_ptr().cast(), size_of_val(&serial) as u32) };
        let end = serial.iter().position(|&c| c == 0).unwrap_or(serial.len());
        return ok
            .then(|| serial_mac(&String::from_utf16_lossy(&serial[..end])))
            .flatten();
    }
    feature(handle, pad.pairing_feature(), buffer)
        .then(|| mac(buffer))
        .flatten()
}

/// Writes one output report, waiting at most [`WRITE_MS`] for it; `false` when
/// it did not go out (the reader then notices a pad that went away on its own).
fn write(handle: HANDLE, event: HANDLE, report: &[u8]) -> bool {
    // SAFETY: plain data; only the event is set.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    overlapped.hEvent = event;
    let mut put = 0;
    // SAFETY: the report and `overlapped` outlive the write: every way out
    // below waits for it to end first.
    let started = unsafe {
        WriteFile(
            handle,
            report.as_ptr(),
            report.len() as u32,
            std::ptr::null_mut(),
            &mut overlapped,
        )
    };
    // SAFETY: plain query.
    if started == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
        return false;
    }
    // SAFETY: the write started above.
    if unsafe { GetOverlappedResultEx(handle, &overlapped, &mut put, WRITE_MS, 0) } != 0 {
        return true;
    }
    // SAFETY: cancel the write and wait for it to end, so nothing reads the
    // report once we return.
    unsafe {
        CancelIoEx(handle, &overlapped);
        GetOverlappedResult(handle, &overlapped, &mut put, 1);
    }
    false
}

/// Opens the pads not open yet, each with a reader thread.
fn scan(m: Mod) {
    let paths = hid_paths();
    {
        let pads = lock();
        // A twin whose pad went away is opened again: over USB, say, after the
        // Bluetooth link dropped with the cable still in.
        TWINS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(path, mac)| paths.contains(path) && pads.iter().any(|pad| pad.mac == Some(*mac)));
    }
    for path in paths {
        // Cheap filter before opening anything: Sony's vendor id is in the
        // path, as `vid_054c` (USB) or `vid&0002054c` (Bluetooth).
        let lower = String::from_utf16_lossy(&path).to_ascii_lowercase();
        if !lower.contains("054c") || in_path(&lower).is_none() {
            continue;
        }
        if lock().iter().any(|pad| pad.path == path)
            || TWINS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|(twin, _)| *twin == path)
        {
            continue;
        }
        let Some((handle, mut reports, pad, dongle)) = open(&path) else {
            continue;
        };
        // The Bluetooth HID service in the path; reports longer than USB's 64
        // bytes are Bluetooth's too.
        let bluetooth = lower.contains("{00001124-") || reports.input.len() > 64;
        let link = Link { pad, dongle, bluetooth };
        let name = pad.name();
        // A paired pad that is switched off can still be listed over
        // Bluetooth, and the DualShock 4 adapter without a pad: it does not
        // answer.
        if !full_reports(handle, pad, &mut reports.feature) {
            // SAFETY: just opened, nothing else has it.
            unsafe { CloseHandle(handle) };
            continue;
        }
        let mac = address(handle, pad, bluetooth, &mut reports.feature);
        let raw = handle as usize;
        let id = path_id(&path);
        let added = {
            let mut pads = lock();
            let twin = mac.is_some() && pads.iter().any(|pad| pad.mac == mac);
            // A hash collision with an open pad would make two pads one.
            let taken = pads.iter().any(|pad| pad.id == id);
            (!twin && !taken).then(|| {
                pads.push(Open {
                    id,
                    path: path.clone(),
                    mac,
                    state: None,
                    packet: 0,
                    rumble: (0, 0),
                });
            })
        };
        if added.is_none() {
            m.info(&format!("{name} already open over the other transport"));
            if let Some(mac) = mac {
                TWINS.lock().unwrap_or_else(PoisonError::into_inner).push((path, mac));
            }
            // SAFETY: just opened, nothing else has it.
            unsafe { CloseHandle(handle) };
            continue;
        }
        m.info(&format!(
            "{name} connected over {}",
            if bluetooth { "Bluetooth" } else { "USB" }
        ));
        if let Err(error) = std::thread::Builder::new()
            .name("PlayStation pad reader".into())
            .spawn(move || read(m, raw as HANDLE, id, link, reports))
        {
            lock().retain(|pad| pad.id != id);
            // SAFETY: just opened, and no reader has it.
            unsafe { CloseHandle(handle) };
            m.warn(&format!("could not start a {name} reader: {error}"));
        }
    }
}

/// What a reader needs to know about its pad.
#[derive(Clone, Copy)]
struct Link {
    pad: Sony,
    /// The DualShock 4 adapter, which reports while no pad is paired.
    dongle: bool,
    bluetooth: bool,
}

/// Reads reports until the pad goes away, then forgets it. Between reports it
/// sends the pad the motor speeds the game asked for, when they changed: here
/// rather than on the game's thread, which a write to a pad that went quiet
/// would hold up.
fn read(m: Mod, handle: HANDLE, id: u64, link: Link, mut reports: Reports) {
    let Link {
        pad: kind,
        dongle,
        bluetooth,
    } = link;
    // Sets the state, returning the motor speeds the game wants.
    let set = |state: Option<PadState>| {
        lock().iter_mut().find(|pad| pad.id == id).map(|pad| {
            if state.is_some() {
                pad.packet = pad.packet.wrapping_add(1);
            }
            pad.state = state;
            pad.rumble
        })
    };
    // SAFETY: unnamed manual-reset events; no security attributes.
    let (event, wrote) = unsafe {
        (
            CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()),
            CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()),
        )
    };
    let settings = config();
    // A new connection's motors are still. `None` until the first report goes
    // out, which sets the light bar and releases a stiff trigger a run that
    // crashed may have left.
    let mut sent: Option<(u16, u16)> = None;
    let mut write_failed = false;
    let why = 'pad: loop {
        if event.is_null() {
            break 'pad "no event";
        }
        let wanted = if settings.rumble {
            lock().iter().find(|pad| pad.id == id).map(|pad| pad.rumble)
        } else {
            None
        };
        let wanted = wanted.unwrap_or((0, 0));
        if sent != Some(wanted) && reports.output > 0 && !wrote.is_null() {
            let first = sent.is_none();
            sent = Some(wanted);
            let report = rumble_report(
                kind,
                bluetooth,
                reports.output,
                Output {
                    low: wanted.0,
                    high: wanted.1,
                    lightbar: if first { settings.lightbar } else { None },
                    release_triggers: first && kind == Sony::DualSense,
                },
            );
            if !write(handle, wrote, &report) && !write_failed {
                write_failed = true;
                m.info(&format!("a {} output report did not go out", kind.name()));
            }
        }
        // SAFETY: plain data; only the event is set.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event;
        let mut got = 0;
        // SAFETY: the buffer and `overlapped` outlive the read: every way out
        // below waits for it to end first.
        let started = unsafe {
            ReadFile(
                handle,
                reports.input.as_mut_ptr(),
                reports.input.len() as u32,
                std::ptr::null_mut(),
                &mut overlapped,
            )
        };
        // SAFETY: plain query.
        if started == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
            break 'pad "read failed";
        }
        loop {
            // SAFETY: the read started above.
            let done = unsafe { GetOverlappedResultEx(handle, &overlapped, &mut got, QUIET_MS, 0) };
            if done != 0 {
                if got == 0 {
                    break 'pad "read nothing";
                }
                break;
            }
            // SAFETY: plain query.
            if unsafe { GetLastError() } != WAIT_TIMEOUT {
                break 'pad "read failed";
            }
            // Silent: whatever was held is not held any more, and the pad may
            // be gone without the read failing.
            set(None);
            if !full_reports(handle, kind, &mut reports.feature) {
                // SAFETY: cancel the read and wait for it to end, so nothing
                // writes into the input buffer once we return.
                unsafe {
                    CancelIoEx(handle, &overlapped);
                    GetOverlappedResult(handle, &overlapped, &mut got, 1);
                }
                break 'pad "not answering";
            }
        }
        let report = reports.input.get(..got as usize).unwrap_or(&[]);
        // The adapter without a pad: nothing held, and no pad listed.
        let state = if dongle && dongle_empty(report) {
            Some(None)
        } else {
            parse(kind, report, bluetooth).map(|mut state| {
                if kind == Sony::DualSense {
                    full_press_short_of_end(&mut state);
                }
                Some(state)
            })
        };
        if let Some(state) = state {
            set(state);
        }
    };
    m.info(&format!(
        "{} disconnected over {} ({why})",
        kind.name(),
        if bluetooth { "Bluetooth" } else { "USB" }
    ));
    lock().retain(|pad| pad.id != id);
    // SAFETY: ours, and nothing uses them any more.
    unsafe {
        for event in [event, wrote] {
            if !event.is_null() {
                CloseHandle(event);
            }
        }
        CloseHandle(handle);
    }
}

/// The pad at `path` opened for reading and writing, which pad it is and
/// whether it is the DualShock 4 adapter; `None` when it is something else or
/// cannot be opened.
fn open(path: &[u16]) -> Option<(HANDLE, Reports, Sony, bool)> {
    let mut name = path.to_vec();
    name.push(0);
    // SAFETY: a terminated path; no security attributes or template.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut attributes = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    // SAFETY: an open device and room for its attributes.
    let ours = unsafe { HidD_GetAttributes(handle, &mut attributes) }
        .then(|| Sony::of(attributes.VendorID, attributes.ProductID))
        .flatten();
    if let Some(pad) = ours
        && let Some(reports) = Reports::for_device(handle)
    {
        let dongle = attributes.VendorID == SONY && attributes.ProductID == DONGLE;
        return Some((handle, reports, pad, dongle));
    }
    // SAFETY: just opened.
    unsafe { CloseHandle(handle) };
    None
}

/// The device paths of the HID devices present, without terminators.
fn hid_paths() -> Vec<Vec<u16>> {
    let mut paths = Vec::new();
    // SAFETY: plain queries into buffers we own; the list is destroyed before
    // returning.
    unsafe {
        let mut guid = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let set = SetupDiGetClassDevsW(
            &guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if set == INVALID_HANDLE_VALUE as isize {
            return paths;
        }
        for index in 0.. {
            let mut interface = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..std::mem::zeroed()
            };
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &guid, index, &mut interface) == 0 {
                break;
            }
            let mut size = 0;
            SetupDiGetDeviceInterfaceDetailW(
                set,
                &interface,
                std::ptr::null_mut(),
                0,
                &mut size,
                std::ptr::null_mut(),
            );
            if size == 0 {
                continue;
            }
            // u64s keep the detail's alignment.
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            let detail = buffer.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &interface,
                detail,
                size,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) == 0
            {
                continue;
            }
            let start = std::ptr::addr_of!((*detail).DevicePath).cast::<u16>();
            let room = (size as usize - std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath)) / 2;
            let wide = std::slice::from_raw_parts(start, room);
            let end = wide.iter().position(|&c| c == 0).unwrap_or(room);
            paths.push(wide[..end].to_vec());
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    paths
}

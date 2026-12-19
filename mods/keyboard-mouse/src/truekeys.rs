//! truekeys, the controls on game build 1.0.2.1: each key sends the game's own
//! control actions for the player's state, the mouse turns the cameras inside
//! their own update and works the menus and the map, and prompts show keycaps.
//! The code is truekeys 0.6.2 (FiveNine/truekeys, GPL-3.0), vendored in
//! `vendor/truekeys` (see its `PORT.md`); this module only decides whether it
//! runs, puts its icon library in the mod's folder and starts it.
//!
//! truekeys' files are the mod's: `truekeys.ini` (written with the defaults
//! the first time, re-read within a second of a change), the icon library, and
//! with `log = on` its logs, all in the mod's folder.

use std::path::Path;

use larp_mod_api::Mod;

/// The icon library the prompts' keycaps come from (built by
/// `vendor/truekeys/tools/build_icon_library.py`).
pub const LIBRARY: &str = "input_icons_truekeys.gfx";
static LIBRARY_BYTES: &[u8] = include_bytes!("../../../vendor/truekeys/out/input_icons_truekeys.gfx");

/// The image truekeys knows (its `standin.rs`): the PE header's link time
/// stamp and image size, checked on top of larp's build id.
const TIME_STAMP: u32 = 0x6AF7_83D4;
const IMAGE_SIZE: u32 = 0x0B06_D000;

/// The `controls` setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controls {
    /// truekeys on 1.0.2.1, the pad on other builds.
    Truekeys,
    /// The keys press the pad's buttons (`bindings.ini`), on every build.
    Pad,
}

/// The `controls` setting's value; `None` if it is neither.
pub fn parse_controls(value: Option<&str>) -> Option<Controls> {
    match value?.trim() {
        "truekeys" => Some(Controls::Truekeys),
        "pad" => Some(Controls::Pad),
        _ => None,
    }
}

/// Whether a mapped PE header (its first bytes) is the image truekeys knows.
pub fn header_is_supported(header: &[u8]) -> bool {
    let u16_at = |at: usize| header.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| {
        header
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let Some(nt) = u32_at(0x3C).map(|v| v as usize) else {
        return false;
    };
    u16_at(0) == Some(0x5A4D)
        && u32_at(nt) == Some(0x0000_4550)
        && u32_at(nt + 8) == Some(TIME_STAMP)
        && u32_at(nt + 0x18 + 56) == Some(IMAGE_SIZE)
}

/// `dir` as truekeys takes a folder: wide, ending in a separator, no null.
pub fn wide_dir(dir: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = dir.encode_utf16().collect();
    if !matches!(wide.last(), Some(&c) if c == u16::from(b'\\') || c == u16::from(b'/')) {
        wide.push(u16::from(b'\\'));
    }
    wide
}

/// Puts the icon library in `dir` unless the same bytes are there; through a
/// temporary file, so a half-written one is never read.
pub fn place_library(dir: &Path) -> std::io::Result<bool> {
    let path = dir.join(LIBRARY);
    if std::fs::read(&path).is_ok_and(|have| have == LIBRARY_BYTES) {
        return Ok(false);
    }
    let tmp = dir.join(format!("{LIBRARY}.tmp"));
    std::fs::write(&tmp, LIBRARY_BYTES)?;
    std::fs::rename(&tmp, &path)?;
    Ok(true)
}

/// Why truekeys cannot run here, or `None`: the build, and a truekeys of its
/// own install (the stand-in DLL in the game's folder), which would hook the
/// same code a second time.
pub fn refusal(m: Mod) -> Option<String> {
    if !m.build().eq_ignore_ascii_case(crate::title::RETAIL_BUILD) {
        return Some("not game build 1.0.2.1".to_owned());
    }
    // SAFETY: `init`: the image's header is mapped and nothing writes it.
    let header = unsafe { m.image_bytes(0, 0x400) };
    if !header.is_some_and(header_is_supported) {
        return Some("the title's header is not the build truekeys knows".to_owned());
    }
    standalone_install().map(|what| {
        format!(
            "truekeys is installed in the game's folder too ({what}): uninstall it with truekeys' own app, or set this mod's controls to pad"
        )
    })
}

/// What truekeys' installer keeps the game's own DLL as, once its stand-in has
/// taken that DLL's place (the PengVIn one: `vcruntime140_1.dll`).
const STAND_IN_ORIGINALS: [&str; 2] = ["amd_fidelityfx_loader_xbox_original.dll", "vcruntime140_1_original.dll"];

/// The folders the title may be in, from larp's command line (`larp run <title
/// exe> --execute`: every argument naming an `.exe`) and the current folder.
/// larp maps the title and its DLLs itself, so Windows knows neither by name.
pub fn title_dirs(
    args: impl IntoIterator<Item = std::ffi::OsString>,
    cwd: Option<std::path::PathBuf>,
) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    let exes = args
        .into_iter()
        .skip(1)
        .map(std::path::PathBuf::from)
        .filter(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")));
    for dir in exes.filter_map(|exe| exe.parent().map(Path::to_path_buf)).chain(cwd) {
        // `game.exe` alone: the current folder, added last anyway.
        if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The first stand-in original in `dirs`: truekeys installed on its own there.
pub fn stand_in_in(dirs: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    dirs.iter()
        .flat_map(|d| STAND_IN_ORIGINALS.iter().map(move |f| d.join(f)))
        .find(|p| p.is_file())
}

/// A truekeys stand-in installed beside the title (which larp maps and starts
/// like the title's other DLLs), or loaded in the process by Windows.
#[cfg(windows)]
fn standalone_install() -> Option<String> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let dirs = title_dirs(std::env::args_os(), std::env::current_dir().ok());
    if let Some(original) = stand_in_in(&dirs) {
        return Some(format!("{} is there", original.display()));
    }
    // A host that loads the title's DLLs through Windows.
    for name in ["amd_fidelityfx_loader_xbox.dll", "vcruntime140_1.dll"] {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: a null-terminated name; GetModuleHandleW takes no reference.
        let module = unsafe { GetModuleHandleW(wide.as_ptr()) };
        // SAFETY: a loaded module and a null-terminated export name.
        if !module.is_null() && unsafe { GetProcAddress(module, c"truekeys_dll_main".as_ptr().cast()) }.is_some() {
            return Some(format!("{name} is truekeys' stand-in"));
        }
    }
    None
}

#[cfg(not(windows))]
fn standalone_install() -> Option<String> {
    None
}

/// Starts truekeys on the title, with its files in the mod's folder. Only from
/// `init`, after [`refusal`] said nothing.
#[cfg(windows)]
pub fn start(m: Mod) {
    match place_library(Path::new(m.dir())) {
        Ok(true) => m.info(&format!("wrote {LIBRARY} in the mod's folder")),
        Ok(false) => {}
        Err(e) => m.warn(&format!(
            "could not write {LIBRARY} in the mod's folder ({e}): prompts keep the pad's buttons"
        )),
    }
    truekeys_runtime::start_in(m.image_base(), wide_dir(m.dir()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_setting() {
        assert_eq!(parse_controls(Some("truekeys")), Some(Controls::Truekeys));
        assert_eq!(parse_controls(Some("pad")), Some(Controls::Pad));
        assert_eq!(parse_controls(Some("vodka")), None);
        assert_eq!(parse_controls(None), None);
    }

    #[test]
    fn folders_end_in_a_separator() {
        let s = |w: Vec<u16>| String::from_utf16(&w).unwrap();
        assert_eq!(s(wide_dir(r"C:\mods\keyboard-mouse")), r"C:\mods\keyboard-mouse\");
        assert_eq!(s(wide_dir(r"C:\mods\keyboard-mouse\")), r"C:\mods\keyboard-mouse\");
        assert_eq!(s(wide_dir("C:/mods/km/")), "C:/mods/km/");
    }

    #[test]
    fn the_supported_header() {
        let mut h = vec![0u8; 0x400];
        h[0..2].copy_from_slice(b"MZ");
        h[0x3C..0x40].copy_from_slice(&0x100u32.to_le_bytes());
        h[0x100..0x104].copy_from_slice(b"PE\0\0");
        h[0x108..0x10C].copy_from_slice(&TIME_STAMP.to_le_bytes());
        h[0x150..0x154].copy_from_slice(&IMAGE_SIZE.to_le_bytes());
        assert!(header_is_supported(&h));
        h[0x108] ^= 1;
        assert!(!header_is_supported(&h));
        assert!(!header_is_supported(&h[..0x40]));
        assert!(!header_is_supported(&[]));
    }

    #[test]
    fn the_title_folder_comes_from_larps_command_line() {
        let args = |a: &[&str]| a.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        let cwd = Some(std::path::PathBuf::from(r"C:\larp"));
        assert_eq!(
            title_dirs(
                args(&[r"C:\larp\larp.exe", "run", r"D:\Games\Title\game.exe", "--execute"]),
                cwd.clone()
            ),
            [
                std::path::PathBuf::from(r"D:\Games\Title"),
                std::path::PathBuf::from(r"C:\larp")
            ]
        );
        // larp's own exe (the first argument) is not the title's; a bare name is the current folder.
        assert_eq!(
            title_dirs(args(&[r"C:\larp\larp.exe", "run", "game.EXE"]), cwd.clone()),
            [std::path::PathBuf::from(r"C:\larp")]
        );
        assert!(title_dirs(args(&[]), None).is_empty());
    }

    #[test]
    fn a_standalone_install_is_found_by_its_kept_original() {
        let dir = std::env::temp_dir().join(format!("km-standin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dirs = [dir.join("missing"), dir.clone()];
        assert_eq!(stand_in_in(&dirs), None);
        std::fs::write(dir.join("amd_fidelityfx_loader_xbox_original.dll"), b"").unwrap();
        assert_eq!(
            stand_in_in(&dirs),
            Some(dir.join("amd_fidelityfx_loader_xbox_original.dll"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_library_is_written_once() {
        let dir = std::env::temp_dir().join(format!("km-truekeys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(place_library(&dir).unwrap());
        assert!(!place_library(&dir).unwrap());
        std::fs::write(dir.join(LIBRARY), b"old").unwrap();
        assert!(place_library(&dir).unwrap());
        assert_eq!(std::fs::read(dir.join(LIBRARY)).unwrap(), LIBRARY_BYTES);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

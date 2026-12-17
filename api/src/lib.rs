//! The contract between larp and the native mods it loads.
//!
//! A mod is a folder in the mods folder: a `mod.toml` manifest
//! ([`manifest`], feature `manifest`) and the DLL it names. larp loads the
//! DLLs of the mods that are turned on after the title's image is mapped and
//! before any title code runs, checks [`API_SYMBOL`] against [`API_VERSION`],
//! then calls [`INIT_SYMBOL`] once with a [`Host`]: the title's build and
//! image, the mod's settings, and the hook functions of
//! `larp_loader::callhook`, which larp runs for the mod (one implementation,
//! one set of code pages). A DLL is never unloaded.
//!
//! A mod's DLL uses [`Mod`] and the [`larp_mod!`] macro, never the raw table:
//!
//! ```ignore
//! fn init(m: larp_mod_api::Mod) -> bool {
//!     if m.setting("mode") == Some("0") {
//!         return true; // off: nothing to place
//!     }
//!     m.info("placing hooks");
//!     true
//! }
//! larp_mod_api::larp_mod!(init);
//! ```
//!
//! What the launcher hands larp, as environment variables: [`ENV_DIR`],
//! [`ENV_ENABLED`] and one [`setting_env`] for each setting.

#[cfg(feature = "manifest")]
pub mod manifest;

/// The version of [`Host`] and of the hook functions' meaning. A mod built
/// for another is not loaded. Raised on any change to [`Host`] but an
/// appended field (which `size` tells apart).
pub const API_VERSION: u32 = 1;

/// The mod's export: `extern "C" fn() -> u32`, the [`API_VERSION`] it was
/// built for ([`larp_mod!`] makes it).
pub const API_SYMBOL: &str = "larp_mod_api_version";
/// The mod's export: `unsafe extern "C" fn(*const Host) -> bool`, called
/// once; `false` when the mod could not do what it is set to (it has said
/// why through [`Mod::error`]). [`larp_mod!`] makes it.
pub const INIT_SYMBOL: &str = "larp_mod_init";

/// The folder of mods, one folder per mod.
pub const ENV_DIR: &str = "LARP_MODS_DIR";
/// The ids of the mods to load, separated by commas. Unset or empty: none.
pub const ENV_ENABLED: &str = "LARP_MODS";

/// The variable that carries a mod's setting: `LARP_MOD_<ID>_<KEY>`, upper
/// case, anything but letters and digits as `_` (`criminal-profile`,
/// `mode`: `LARP_MOD_CRIMINAL_PROFILE_MODE`).
pub fn setting_env(mod_id: &str, key: &str) -> String {
    let mut name = String::from("LARP_MOD_");
    for (i, part) in [mod_id, key].into_iter().enumerate() {
        if i > 0 {
            name.push('_');
        }
        name.extend(part.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }));
    }
    name
}

/// A string across the boundary: UTF-8, not terminated. The [`Host`]'s
/// strings live as long as the process.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Str {
    pub ptr: *const u8,
    pub len: usize,
}

impl Str {
    pub fn of(s: &str) -> Str {
        Str { ptr: s.as_ptr(), len: s.len() }
    }

    /// # Safety
    /// `ptr..ptr + len` is UTF-8 that lives for `'a`.
    pub unsafe fn as_str<'a>(self) -> &'a str {
        if self.len == 0 {
            return "";
        }
        // SAFETY: the caller's promise.
        unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(self.ptr, self.len)) }
    }
}

/// The general registers as the hook's thunk saved them, lowest address
/// first; `ret` is the return address on the stack, which a [`Before`] may
/// replace with an [`Mod::after_stub`]. Changed registers are what the
/// title then runs with. xmm0-5 and the flags are saved and restored too.
/// Same layout as `larp_loader::callhook::Regs`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Regs {
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub flags: u64,
    pub ret: u64,
}

/// Called before the hooked code, with the saved registers, on a 16-byte
/// aligned stack with its shadow space.
pub type Before = unsafe extern "C" fn(*mut Regs);
/// Called when a function whose return a [`Before`] took returns: its
/// `rax`, and the slot to write the real return address into.
pub type After = unsafe extern "C" fn(u64, *mut u64);

/// One of the mod's settings, as the launcher (or the user's environment)
/// gave it, or its default.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    pub key: Str,
    pub value: Str,
}

/// How a message is logged ([`Host::log`]).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
}

/// What larp gives a mod. Lives as long as the process. Every function
/// takes the table it came in, so larp knows which mod calls; a refused
/// hook is logged by larp with the reason, under the mod's id.
#[repr(C)]
pub struct Host {
    /// [`API_VERSION`].
    pub version: u32,
    /// `size_of::<Host>()` as larp built it: fields past it are absent.
    pub size: u32,
    /// The mod's id (its manifest's `id`).
    pub mod_id: Str,
    /// The mod's folder, where its manifest is.
    pub mod_dir: Str,
    /// The title executable's BLAKE3, lower-case hex.
    pub build: Str,
    /// Where the title's image is mapped, and its size.
    pub image_base: usize,
    pub image_size: usize,
    /// Every setting the manifest declares, with its value.
    pub settings: *const Setting,
    pub settings_len: usize,
    /// Logs `message` under the mod's id.
    pub log: unsafe extern "C" fn(host: *const Host, level: u32, message: Str),
    /// `larp_loader::callhook::hook_entry`: the function entry at `entry`,
    /// whose first bytes must be the prologue (whole, position-independent
    /// instructions, at least 5 bytes), runs `before`, then the prologue,
    /// then the rest. `false`, changing nothing, if the bytes differ.
    pub hook_entry: unsafe extern "C" fn(
        host: *const Host,
        entry: usize,
        prologue: *const u8,
        prologue_len: usize,
        before: Before,
    ) -> bool,
    /// `larp_loader::callhook::redirect_call`: the `call target` at `site`
    /// runs `before`, then `target`. `false`, changing nothing, unless the
    /// 5 bytes there are that call.
    pub redirect_call: unsafe extern "C" fn(host: *const Host, site: usize, target: usize, before: Before) -> bool,
    /// `larp_loader::callhook::patch_bytes`: writes `new` at `at` if the
    /// bytes there are `expected`. `false`, changing nothing, otherwise.
    pub patch_bytes: unsafe extern "C" fn(
        host: *const Host,
        at: usize,
        expected: *const u8,
        expected_len: usize,
        new: *const u8,
        new_len: usize,
    ) -> bool,
    /// `larp_loader::callhook::after_stub`: the address of a stub that
    /// calls `after`, made once for each routine; 0 if it could not be made.
    pub after_stub: unsafe extern "C" fn(host: *const Host, after: After) -> usize,
}

/// A mod's view of its [`Host`].
#[derive(Clone, Copy)]
pub struct Mod {
    host: &'static Host,
}

// SAFETY: the table is never changed after larp makes it and lives as long as
// the process; `log` may be called from any thread (larp's tracing). The hook
// functions are `unsafe` and only for `init`, whatever the thread.
unsafe impl Send for Mod {}
// SAFETY: as above.
unsafe impl Sync for Mod {}

impl Mod {
    /// The host, if it is one this crate knows: [`API_VERSION`] and no
    /// smaller than ours.
    ///
    /// # Safety
    /// `host` is null or the table larp passed [`INIT_SYMBOL`].
    pub unsafe fn from_host(host: *const Host) -> Option<Mod> {
        // SAFETY: the caller's promise; the table lives as long as the process.
        let host = unsafe { host.as_ref()? };
        (host.version == API_VERSION && host.size as usize >= size_of::<Host>()).then_some(Mod { host })
    }

    pub fn id(&self) -> &'static str {
        // SAFETY: the host's strings live as long as the process.
        unsafe { self.host.mod_id.as_str() }
    }

    pub fn dir(&self) -> &'static str {
        // SAFETY: as `id`.
        unsafe { self.host.mod_dir.as_str() }
    }

    /// The title executable's BLAKE3, lower-case hex.
    pub fn build(&self) -> &'static str {
        // SAFETY: as `id`.
        unsafe { self.host.build.as_str() }
    }

    pub fn image_base(&self) -> usize {
        self.host.image_base
    }

    pub fn image_size(&self) -> usize {
        self.host.image_size
    }

    /// `len` bytes of the title's image from `rva`; `None` past its end.
    ///
    /// # Safety
    /// Only for bytes nothing writes while the slice is held: the title's
    /// code, or anything before title code runs (`init`).
    pub unsafe fn image_bytes(&self, rva: usize, len: usize) -> Option<&'static [u8]> {
        (rva.checked_add(len)? <= self.host.image_size).then(|| {
            // SAFETY: inside the mapped image, which larp keeps readable for the
            // whole run; the caller's promise that nothing writes it.
            unsafe { std::slice::from_raw_parts((self.host.image_base + rva) as *const u8, len) }
        })
    }

    /// Every setting, as (key, value).
    pub fn settings(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let all: &'static [Setting] = if self.host.settings_len == 0 {
            &[]
        } else {
            // SAFETY: larp's array of `settings_len`, living as long as the process.
            unsafe { std::slice::from_raw_parts(self.host.settings, self.host.settings_len) }
        };
        // SAFETY: as `id`.
        all.iter().map(|s| unsafe { (s.key.as_str(), s.value.as_str()) })
    }

    /// A setting's value; `None` if the manifest declares no such key.
    pub fn setting(&self, key: &str) -> Option<&'static str> {
        self.settings().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    pub fn log(&self, level: Level, message: &str) {
        // SAFETY: the host's function, given its own table.
        unsafe { (self.host.log)(self.host, level as u32, Str::of(message)) }
    }

    pub fn error(&self, message: &str) {
        self.log(Level::Error, message);
    }

    pub fn warn(&self, message: &str) {
        self.log(Level::Warn, message);
    }

    pub fn info(&self, message: &str) {
        self.log(Level::Info, message);
    }

    pub fn debug(&self, message: &str) {
        self.log(Level::Debug, message);
    }

    /// See [`Host::hook_entry`].
    ///
    /// # Safety
    /// Only from [`INIT_SYMBOL`] (no title thread runs yet); no code jumps
    /// into the middle of the prologue.
    pub unsafe fn hook_entry(&self, entry: usize, prologue: &[u8], before: Before) -> bool {
        // SAFETY: the caller's promise; the slice outlives the call.
        unsafe { (self.host.hook_entry)(self.host, entry, prologue.as_ptr(), prologue.len(), before) }
    }

    /// See [`Host::redirect_call`].
    ///
    /// # Safety
    /// Only from [`INIT_SYMBOL`] (no title thread runs yet).
    pub unsafe fn redirect_call(&self, site: usize, target: usize, before: Before) -> bool {
        // SAFETY: the caller's promise.
        unsafe { (self.host.redirect_call)(self.host, site, target, before) }
    }

    /// See [`Host::patch_bytes`].
    ///
    /// # Safety
    /// Only from [`INIT_SYMBOL`] (no title thread runs yet).
    pub unsafe fn patch_bytes(&self, at: usize, expected: &[u8], new: &[u8]) -> bool {
        // SAFETY: the caller's promise; the slices outlive the call.
        unsafe {
            (self.host.patch_bytes)(self.host, at, expected.as_ptr(), expected.len(), new.as_ptr(), new.len())
        }
    }

    /// See [`Host::after_stub`]; `None` if it could not be made.
    pub fn after_stub(&self, after: After) -> Option<usize> {
        // SAFETY: the host's function, given its own table.
        match unsafe { (self.host.after_stub)(self.host, after) } {
            0 => None,
            stub => Some(stub),
        }
    }
}

/// Whether `code` (5 bytes at address `site`) is `call target`.
pub fn is_call_to(code: &[u8], site: usize, target: usize) -> bool {
    code.len() >= 5
        && code[0] == 0xE8
        && (site as i64 + 5 + i64::from(i32::from_le_bytes([code[1], code[2], code[3], code[4]]))) as usize == target
}

/// Makes the mod's two exports from `fn init(Mod) -> bool`.
#[macro_export]
macro_rules! larp_mod {
    ($init:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn larp_mod_api_version() -> u32 {
            $crate::API_VERSION
        }

        /// # Safety
        /// Called by larp once, with its table, before any title code runs.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn larp_mod_init(host: *const $crate::Host) -> bool {
            // SAFETY: larp's table.
            match unsafe { $crate::Mod::from_host(host) } {
                Some(m) => $init(m),
                None => false,
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_env_names() {
        assert_eq!(setting_env("criminal-profile", "mode"), "LARP_MOD_CRIMINAL_PROFILE_MODE");
        assert_eq!(setting_env("a.b", "x y"), "LARP_MOD_A_B_X_Y");
    }

    #[test]
    fn regs_layout_matches_the_thunk() {
        assert_eq!(size_of::<Regs>(), 9 * 8);
        assert_eq!(std::mem::offset_of!(Regs, ret), 8 * 8);
    }

    #[test]
    fn call_detection() {
        // call +0x10 at 0x1000: target 0x1015.
        assert!(is_call_to(&[0xE8, 0x10, 0, 0, 0], 0x1000, 0x1015));
        assert!(!is_call_to(&[0xE9, 0x10, 0, 0, 0], 0x1000, 0x1015));
        // call -5 at 0x1000: itself.
        assert!(is_call_to(&[0xE8, 0xFB, 0xFF, 0xFF, 0xFF], 0x1000, 0x1000));
    }
}

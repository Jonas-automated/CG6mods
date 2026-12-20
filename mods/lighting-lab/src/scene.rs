//! The `scene` setting: a night drive the same every run, for looking at a
//! car's lights and shadows without anybody at the pad.
//!
//! Once the player is in the world, the mod waits `SETTLE`, finds the road
//! nearest the player, has the game make a sedan there facing along it
//! (through its vehicle create queue, as VISE does), puts the player in its
//! driver's seat, starts it, switches its lights on, and then drives it
//! forward, stops, back, stops: `ROUNDS` times, on the same stretch of road. Every step and the vehicle's place every second go
//! to the log, so pictures taken meanwhile (larp's pad script `shot` step)
//! can be matched with what the car was doing.
//!
//! The steps run after the clock tick returns, on the title's thread that
//! runs it, through the natives' own handlers, as a script calls them: a
//! handler takes `{args, result, count}`, entity handles are two cells,
//! positions two (x | y << 32, then z). The handlers and their hashes are
//! VISE's research of 1.0.2.1 (docs/natives-verified-1.0.2.1.md, MIT); each
//! is checked for its hash in its first bytes before anything is placed.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// A native: its handler and the hash its code embeds.
pub(crate) struct Native {
    pub rva: usize,
    pub hash: u64,
    pub name: &'static str,
}

pub(crate) const PLAYER_PED_ID: Native = Native {
    rva: 0x450_4480,
    hash: 0x6471_F11F_F69D_8A77,
    name: "PLAYER_PED_ID",
};
pub(crate) const DOES_ENTITY_EXIST: Native = Native {
    rva: 0x3C0_7510,
    hash: 0xD1F0_E988_2BD4_2914,
    name: "DOES_ENTITY_EXIST",
};
pub(crate) const GET_ENTITY_COORDS: Native = Native {
    rva: 0x3C0_9D00,
    hash: 0x6C66_0BB2_5792_A0F9,
    name: "GET_ENTITY_COORDS",
};
pub(crate) const GET_ENTITY_HEADING: Native = Native {
    rva: 0x3C0_9ED0,
    hash: 0x91D0_AAF8_3DCF_226A,
    name: "GET_ENTITY_HEADING",
};
pub(crate) const GET_PLAYERS_LAST_VEHICLE: Native = Native {
    rva: 0x450_1530,
    hash: 0xF4F4_E615_D069_188D,
    name: "GET_PLAYERS_LAST_VEHICLE",
};
pub(crate) const GET_CLOSEST_VEHICLE: Native = Native {
    rva: 0x4A8_24C0,
    hash: 0xC9BA_E7E4_AD0B_A2FC,
    name: "GET_CLOSEST_VEHICLE",
};
pub(crate) const SET_PED_INTO_VEHICLE: Native = Native {
    rva: 0x4BF_8EA0,
    hash: 0x61E3_F9C2_08A4_F29D,
    name: "SET_PED_INTO_VEHICLE",
};
pub(crate) const IS_PED_IN_ANY_VEHICLE: Native = Native {
    rva: 0x4BF_5E90,
    hash: 0xE2DA_35F4_6685_4298,
    name: "IS_PED_IN_ANY_VEHICLE",
};
pub(crate) const SET_VEHICLE_ENGINE_ON: Native = Native {
    rva: 0x4A9_3160,
    hash: 0x3465_D187_49B3_05EB,
    name: "SET_VEHICLE_ENGINE_ON",
};
pub(crate) const SET_VEHICLE_LIGHTS: Native = Native {
    rva: 0x4A9_3C10,
    hash: 0x6AD3_5182_9D60_F5F1,
    name: "SET_VEHICLE_LIGHTS",
};
pub(crate) const SET_VEHICLE_FORWARD_SPEED: Native = Native {
    rva: 0x4A9_33C0,
    hash: 0x60ED_0918_0606_D50B,
    name: "SET_VEHICLE_FORWARD_SPEED",
};

pub(crate) const GET_CLOSEST_VEHICLE_NODE_WITH_HEADING: Native = Native {
    rva: 0x445_DBE0,
    hash: 0x34DB_CCAB_DC30_02B3,
    name: "GET_CLOSEST_VEHICLE_NODE_WITH_HEADING",
};
pub(crate) const REQUEST_MODEL: Native = Native {
    rva: 0x446_1060,
    hash: 0x9DB9_03CF_05D7_01C5,
    name: "REQUEST_MODEL",
};
pub(crate) const HAS_MODEL_LOADED: Native = Native {
    rva: 0x446_95E0,
    hash: 0x622A_2E49_ED7C_4747,
    name: "HAS_MODEL_LOADED",
};
pub(crate) const SET_MODEL_AS_NO_LONGER_NEEDED: Native = Native {
    rva: 0x446_0770,
    hash: 0xD742_B065_B526_9106,
    name: "SET_MODEL_AS_NO_LONGER_NEEDED",
};

/// The game's vehicle create queue's submit: `(request, callbacks, status)
/// -> request id` (VISE's `hooks.vehicle_create`), and its first bytes.
pub(crate) const SUBMIT: usize = 0x4AB_E250;
pub(crate) const SUBMIT_ENTRY: [u8; 12] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x68, 0x08, 0x00, 0x00];

pub(crate) const GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD: Native = Native {
    rva: 0x3E8_5910,
    hash: 0x9CE6_1954_D5D6_3565,
    name: "GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD",
};

pub(crate) const IS_POINT_ON_ROAD: Native = Native {
    rva: 0x445_FF20,
    hash: 0x03AC_94F6_EDA4_0B54,
    name: "IS_POINT_ON_ROAD",
};

pub(crate) const SET_ENTITY_INVINCIBLE: Native = Native {
    rva: 0x3C1_4370,
    hash: 0x3BD9_0347_5A3C_78C9,
    name: "SET_ENTITY_INVINCIBLE",
};
pub(crate) const SET_VEHICLE_FIXED: Native = Native {
    rva: 0x4A9_3300,
    hash: 0x562E_51A9_867E_ED7D,
    name: "SET_VEHICLE_FIXED",
};
pub(crate) const SET_VEHICLE_CAN_BE_VISIBLY_DAMAGED: Native = Native {
    rva: 0x4A9_2270,
    hash: 0x17EE_ABE3_B407_ECE5,
    name: "SET_VEHICLE_CAN_BE_VISIBLY_DAMAGED",
};

pub(crate) const CUT_GAMEPLAY_CAM_TO_RELATIVE_HEADING_AND_PITCH: Native = Native {
    rva: 0x3CD_0020,
    hash: 0x19A2_2EB7_9460_2C16,
    name: "_CUT_GAMEPLAY_CAM_TO_RELATIVE_HEADING_AND_PITCH",
};

pub(crate) const SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME: Native = Native {
    rva: 0x4A9_2990,
    hash: 0x03D8_4ECC_9F9C_8B14,
    name: "SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME",
};
pub(crate) const CLEAR_AMBIENT_VEHICLE_POPULATION: Native = Native {
    rva: 0x3CC_E090,
    hash: 0xDDC1_7215_3612_9101,
    name: "_CLEAR_AMBIENT_VEHICLE_POPULATION",
};

pub(crate) const IS_CINEMATIC_IDLE_CAM_RENDERING: Native = Native {
    rva: 0x3CD_3DC0,
    hash: 0x7A1B_32DF_74B5_2D9A,
    name: "IS_CINEMATIC_IDLE_CAM_RENDERING",
};
pub(crate) const TRIGGER_CINEMATIC_CAM_EXIT: Native = Native {
    rva: 0x3CD_9730,
    hash: 0x2C3F_3E76_6539_A5C9,
    name: "_TRIGGER_CINEMATIC_CAM_EXIT",
};

pub(crate) const NATIVES: [&Native; 25] = [
    &IS_CINEMATIC_IDLE_CAM_RENDERING,
    &TRIGGER_CINEMATIC_CAM_EXIT,
    &SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME,
    &CLEAR_AMBIENT_VEHICLE_POPULATION,
    &CUT_GAMEPLAY_CAM_TO_RELATIVE_HEADING_AND_PITCH,
    &SET_ENTITY_INVINCIBLE,
    &SET_VEHICLE_FIXED,
    &SET_VEHICLE_CAN_BE_VISIBLY_DAMAGED,
    &IS_POINT_ON_ROAD,
    &GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD,
    &GET_CLOSEST_VEHICLE_NODE_WITH_HEADING,
    &REQUEST_MODEL,
    &HAS_MODEL_LOADED,
    &SET_MODEL_AS_NO_LONGER_NEEDED,
    &GET_PLAYERS_LAST_VEHICLE,
    &PLAYER_PED_ID,
    &DOES_ENTITY_EXIST,
    &GET_ENTITY_COORDS,
    &GET_ENTITY_HEADING,
    &GET_CLOSEST_VEHICLE,
    &SET_PED_INTO_VEHICLE,
    &IS_PED_IN_ANY_VEHICLE,
    &SET_VEHICLE_ENGINE_ON,
    &SET_VEHICLE_LIGHTS,
    &SET_VEHICLE_FORWARD_SPEED,
];

/// How far into a handler its embedded hash is looked for.
pub(crate) const HASH_WITHIN: usize = 0x180;

/// Whether `code` (a handler's first bytes) embeds `hash`.
pub(crate) fn embeds(code: &[u8], hash: u64) -> bool {
    code.windows(8).any(|w| w == hash.to_le_bytes())
}

/// `scene`'s values.
pub const SCENE_OFF: u32 = 0;
pub const SCENE_DRIVE: u32 = 1;
/// The car parked on the road, lights on, still: for where its light falls.
pub const SCENE_LIGHTS: u32 = 2;

pub fn parse_scene(value: &str) -> Option<u32> {
    match value {
        "off" => Some(SCENE_OFF),
        "drive" => Some(SCENE_DRIVE),
        "lights" => Some(SCENE_LIGHTS),
        _ => None,
    }
}

pub(crate) static SCENE: AtomicU32 = AtomicU32::new(SCENE_OFF);

/// The lights scene's views of the parked car: the game's own camera turned
/// about it (heading and pitch relative to the car, degrees), each held for
/// `VIEW` and then the next, round and round.
const VIEWS: [(&str, f32, f32); 5] = [
    ("front quarter", 145.0, -12.0),
    ("front", 180.0, -18.0),
    ("side", 90.0, -25.0),
    ("high behind", 0.0, -35.0),
    ("behind", 0.0, -15.0),
];
const VIEW: Duration = Duration::from_secs(10);
/// The drive's view for each round (forward, stop, back, stop), as `VIEWS`.
const DRIVE_VIEWS: [(&str, f32, f32); 4] = [
    ("side", 90.0, -25.0),
    ("high behind", 0.0, -35.0),
    ("front quarter", 145.0, -12.0),
    ("behind", 0.0, -15.0),
];

/// The car the scene makes: a four-door sedan (VISE's cookbook's model).
const SEDAN: u64 = 0xBF0A_70C5_2349_C98F;
/// After the player is first in the world: the save's fade in and streaming.
const SETTLE: Duration = Duration::from_secs(15);
/// The player counts as in the world once this far from the origin (where
/// the player stands while a save loads) and still for `STILL`.
const AWAY: f32 = 50.0;
const STILL: Duration = Duration::from_secs(5);
/// How long each of loading, making and finding the car may take.
const GIVE_UP: Duration = Duration::from_secs(15);
/// The drive: forward at `SPEED` for `DRIVE`, stopped for `STOP`, back for
/// `DRIVE`, stopped: `ROUNDS` times, so the car stays on the road's stretch.
const SPEED: f32 = 5.0;
/// The drive's speed in metres a second: `LIGHTING_LAB_SPEED` in the
/// environment (1 to 40) for a test at another speed, else `SPEED`. The
/// road must be straight and clear for three seconds of it both ways.
fn drive_speed() -> f32 {
    static ASKED: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        std::env::var("LIGHTING_LAB_SPEED")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| (1.0..=40.0).contains(v))
            .unwrap_or(SPEED)
    })
}
const DRIVE: Duration = Duration::from_secs(3);
const STOP: Duration = Duration::from_secs(6);
const ROUNDS: u32 = 4;

type Handle = [u64; 2];

#[repr(C)]
struct Ctx {
    args: *mut u64,
    result: *mut u64,
    count: i32,
    reserved: i32,
}

#[repr(C, align(32))]
struct Cells([u64; 16]);

/// Calls a native's handler with `args`; its result cells.
///
/// # Safety
/// On the title's thread a script's native call could run on; `base` is the
/// title's image, `n`'s handler checked; pointers in `args` valid for it.
unsafe fn call(base: usize, n: &Native, args: &[u64]) -> [u64; 16] {
    let mut a = Cells([0; 16]);
    a.0[..args.len()].copy_from_slice(args);
    let mut r = Cells([0; 16]);
    let mut ctx = Ctx {
        args: a.0.as_mut_ptr(),
        result: r.0.as_mut_ptr(),
        count: args.len() as i32,
        reserved: 0,
    };
    // SAFETY: the caller's promise; the handler reads `count` cells and writes
    // at most 16 result cells.
    unsafe {
        let handler: unsafe extern "C" fn(*mut Ctx) = std::mem::transmute(base + n.rva);
        handler(&mut ctx);
    }
    r.0
}

fn f32_cell(v: f32) -> u64 {
    u64::from(v.to_bits())
}

fn v3_cells(x: f32, y: f32, z: f32) -> [u64; 2] {
    [
        u64::from(x.to_bits()) | u64::from(y.to_bits()) << 32,
        u64::from(z.to_bits()),
    ]
}

fn v3_of(cells: &[u64]) -> (f32, f32, f32) {
    (
        f32::from_bits(cells[0] as u32),
        f32::from_bits((cells[0] >> 32) as u32),
        f32::from_bits(cells[1] as u32),
    )
}

type V3 = (f32, f32, f32);

/// The create queue's request (0xC0 bytes in 1.0.2.1), as VISE fills it for
/// a plain vehicle.
#[repr(C, align(16))]
struct Request([u8; 0xC0]);

impl Request {
    fn plain(model: u64, (x, y, z): V3, heading: f32) -> Self {
        let mut r = Request([0; 0xC0]);
        let mut put = |at: usize, b: &[u8]| r.0[at..at + b.len()].copy_from_slice(b);
        put(0x00, &model.to_le_bytes());
        put(0x1C, &(-1i32).to_le_bytes()); // region: the default
        put(0x20, &x.to_le_bytes());
        put(0x24, &y.to_le_bytes());
        put(0x28, &z.to_le_bytes());
        put(0x30, &heading.to_le_bytes()); // radians
        put(0x3A, &[1]);
        put(0x45, &[1]);
        put(0x54, &3.0f32.to_le_bytes()); // placement radius
        put(0x60, &9u32.to_le_bytes()); // room for 9 mods inline, none
        put(0xB4, &(-1i32).to_le_bytes()); // no source
        r
    }
}

enum Step {
    /// Waiting for the player in the world: where they were last, since when.
    Wait(Option<(V3, Instant)>),
    /// The player is there since then.
    Settle(Instant),
    /// The car's model asked for since then, to go at the road's place.
    Load {
        at: V3,
        heading: f32,
        since: Instant,
    },
    /// The car asked for since then; looked for there.
    Find {
        at: V3,
        since: Instant,
    },
    /// In `vehicle`: phase `phase` (0 before the first drive; odd driving,
    /// even stopped) since `since`.
    Drive {
        vehicle: Handle,
        phase: u32,
        since: Instant,
    },
    /// Parked in `vehicle`, lights on, since `since` (the lights scene).
    Parked {
        vehicle: Handle,
        since: Instant,
        /// The view (into `VIEWS`, counting up) and since when.
        view: usize,
        view_since: Instant,
    },
    Done,
}

struct State {
    step: Step,
    last_said: Option<Instant>,
    idle_exits: u32,
}

static STATE: Mutex<State> = Mutex::new(State {
    step: Step::Wait(None),
    last_said: None,
    idle_exits: 0,
});

/// The road node nearest `at` and the road's heading (radians), trying the
/// node kinds in turn; each answer is logged.
///
/// # Safety
/// As [`tick`].
unsafe fn road(base: usize, (x, y, z): V3) -> Option<(V3, f32)> {
    let [p0, p1] = v3_cells(x, y, z);
    for flags in [1u64, 0, 3] {
        let mut out = Cells([0; 16]);
        let mut h = 0f32;
        // SAFETY: the caller's promise; `out` is 32-byte aligned (the handler
        // writes it with an aligned store), `h` an f32.
        let found = unsafe {
            call(
                base,
                &GET_CLOSEST_VEHICLE_NODE_WITH_HEADING,
                &[p0, p1, out.0.as_mut_ptr() as u64, &raw mut h as u64, flags],
            )
        }[0] & 0xff
            != 0;
        let p @ (rx, ry, rz) = v3_of(&out.0);
        super::info(&format!(
            "scene: road node (kinds {flags}): {found}, ({rx:.1}, {ry:.1}, {rz:.1}), {:.0} degrees",
            h.to_degrees()
        ));
        if found && rx.is_finite() && p != (0.0, 0.0, 0.0) && ((rx - x).powi(2) + (ry - y).powi(2)).sqrt() < 150.0 {
            return Some((p, h));
        }
    }
    None
}

/// The ground's height under `(x, y)`, looked for from `from_z` down.
///
/// # Safety
/// As [`tick`].
unsafe fn ground(base: usize, x: f32, y: f32, from_z: f32) -> Option<f32> {
    let [p0, p1] = v3_cells(x, y, from_z);
    let mut z = f32::NAN;
    // SAFETY: the caller's promise; no normal asked for (null).
    let found = unsafe {
        call(
            base,
            &GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD,
            &[p0, p1, &raw mut z as u64, 0],
        )
    }[0] & 0xff
        != 0;
    (found && z.is_finite()).then_some(z)
}

/// Open ground near `at` for the car: a level strip 48 m long, above the
/// sea (not the canal's bed) and below the player (not a roof or balcony),
/// looked for on rings 10 to 60 m out; a strip the game counts as road all
/// along is taken first. Its middle and heading (radians, along the strip).
///
/// # Safety
/// As [`tick`].
unsafe fn open_ground(base: usize, (x, y, z): V3) -> Option<(V3, f32)> {
    const ALONG: [f32; 9] = [-24.0, -18.0, -12.0, -6.0, 0.0, 6.0, 12.0, 18.0, 24.0];
    let mut best: Option<(V3, f32)> = None;
    let mut looked = 0;
    for r in (10..=60).step_by(5) {
        for i in 0..16 {
            let a = i as f32 * std::f32::consts::PI / 8.0;
            let (cx, cy) = (x - a.sin() * r as f32, y + a.cos() * r as f32);
            // Along the strip: any of eight ways through the point.
            for j in 0..8 {
                let h = j as f32 * std::f32::consts::PI / 8.0;
                let (dx, dy) = (-h.sin(), h.cos());
                looked += 1;
                // SAFETY (each call): the caller's promise.
                let Some(zs) = ALONG
                    .iter()
                    .map(|&d| unsafe { ground(base, cx + dx * d, cy + dy * d, z + 10.0) })
                    .collect::<Option<Vec<f32>>>()
                else {
                    continue;
                };
                let z0 = zs[4];
                let level = zs.windows(2).all(|w| (w[1] - w[0]).abs() < 0.8);
                if !level || zs.iter().any(|&g| g < 0.6) || z0 > z - 1.5 {
                    continue;
                }
                let on_road = ALONG.iter().zip(&zs).all(|(&d, &g)| {
                    let [p0, p1] = v3_cells(cx + dx * d, cy + dy * d, g + 0.5);
                    let r = unsafe { call(base, &IS_POINT_ON_ROAD, &[p0, p1]) };
                    r[0] & 0xff != 0
                });
                if on_road {
                    super::info(&format!(
                        "scene: road at ({cx:.1}, {cy:.1}, {z0:.1}), {r} m out, along {:.0} degrees ({looked} places \
                         looked at)",
                        h.to_degrees()
                    ));
                    return Some(((cx, cy, z0), h));
                }
                if best.is_none() {
                    best = Some(((cx, cy, z0), h));
                }
            }
        }
    }
    let (p, h) = best?;
    super::info(&format!(
        "scene: no road; level ground at ({:.1}, {:.1}, {:.1}), {:.0} m out, along {:.0} degrees ({looked} places \
         looked at)",
        p.0,
        p.1,
        p.2,
        ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt(),
        h.to_degrees()
    ));
    Some((p, h))
}

/// Holds the game's camera at a view of the car (degrees round and down);
/// with nobody at the pad the game goes to its idle camera after a while, so
/// that is sent back each time (`idle_exits` counts them, for the log).
///
/// # Safety
/// As [`tick`].
unsafe fn hold_view(base: usize, round: f32, down: f32, idle_exits: &mut u32) {
    // SAFETY (each call): the caller's promise.
    if unsafe { call(base, &IS_CINEMATIC_IDLE_CAM_RENDERING, &[]) }[0] & 0xff != 0 {
        unsafe { call(base, &TRIGGER_CINEMATIC_CAM_EXIT, &[]) };
        *idle_exits += 1;
        if idle_exits.is_power_of_two() {
            super::info(&format!("scene: the idle camera came, sent back ({idle_exits} times)"));
        }
    }
    unsafe {
        call(
            base,
            &CUT_GAMEPLAY_CAM_TO_RELATIVE_HEADING_AND_PITCH,
            &[f32_cell(round.to_radians()), f32_cell(down.to_radians())],
        )
    };
}

/// One tick of the scene, after the clock tick returned.
///
/// # Safety
/// On the title's thread that ran the tick; `base` the title's image, the
/// natives and the submit checked.
pub(crate) unsafe fn tick(base: usize) {
    if SCENE.load(Relaxed) == SCENE_OFF {
        return;
    }
    let Ok(mut s) = STATE.try_lock() else { return };
    let now = Instant::now();
    // SAFETY (every `call` below): the caller's promise.
    let ped: Handle = {
        let r = unsafe { call(base, &PLAYER_PED_ID, &[]) };
        [r[0], r[1]]
    };
    let exists = |h: Handle| h != [0, 0] && unsafe { call(base, &DOES_ENTITY_EXIST, &h) }[0] & 0xff != 0;
    let coords = |h: Handle| v3_of(&unsafe { call(base, &GET_ENTITY_COORDS, &[h[0], h[1], 1]) });
    let heading = |h: Handle| f32::from_bits(unsafe { call(base, &GET_ENTITY_HEADING, &h) }[0] as u32);
    // Once the player is in the world: no traffic, moving or parked, so
    // every run of the scene has the same cars (and lights) about.
    if !matches!(s.step, Step::Wait(_)) {
        unsafe { call(base, &SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME, &[f32_cell(0.0)]) };
    }
    match s.step {
        Step::Wait(last) => {
            if !exists(ped) {
                return;
            }
            let p @ (x, y, z) = coords(ped);
            if x.abs().max(y.abs()) < AWAY {
                s.step = Step::Wait(None);
                return;
            }
            match last {
                Some(((lx, ly, lz), since)) if (x - lx).abs() + (y - ly).abs() + (z - lz).abs() < 1.0 => {
                    if now.duration_since(since) >= STILL {
                        super::info(&format!(
                            "scene: the player is in the world at ({x:.1}, {y:.1}, {z:.1})"
                        ));
                        unsafe { call(base, &CLEAR_AMBIENT_VEHICLE_POPULATION, &[]) };
                        s.step = Step::Settle(now);
                    }
                }
                _ => s.step = Step::Wait(Some((p, now))),
            }
        }
        Step::Settle(at) => {
            if now.duration_since(at) < SETTLE {
                return;
            }
            let (x, y, z) = coords(ped);
            let Some((place, h)) =
                (unsafe { road(base, (x, y, z)) }).or_else(|| unsafe { open_ground(base, (x, y, z)) })
            else {
                super::warn("scene: no road and no open ground near the player: given up");
                s.step = Step::Done;
                return;
            };
            let (px, py, pz) = place;
            super::info(&format!(
                "scene: a sedan is asked for at ({px:.1}, {py:.1}, {pz:.1}), heading {:.0} degrees, {:.0} m from the player",
                h.to_degrees(),
                ((px - x).powi(2) + (py - y).powi(2)).sqrt()
            ));
            unsafe { call(base, &CLEAR_AMBIENT_VEHICLE_POPULATION, &[]) };
            unsafe { call(base, &REQUEST_MODEL, &[SEDAN]) };
            s.step = Step::Load {
                at: (px, py, pz + 0.5),
                heading: h,
                since: now,
            };
        }
        Step::Load { at, heading: h, since } => {
            if unsafe { call(base, &HAS_MODEL_LOADED, &[SEDAN]) }[0] & 0xff == 0 {
                if now.duration_since(since) >= GIVE_UP {
                    super::warn("scene: the sedan's model did not load: given up");
                    s.step = Step::Done;
                } else {
                    unsafe { call(base, &REQUEST_MODEL, &[SEDAN]) };
                }
                return;
            }
            let mut request = Request::plain(SEDAN, at, h);
            // The mods pointer: the request's own inline room (+0x70).
            let inline = request.0.as_ptr() as u64 + 0x70;
            request.0[0x68..0x70].copy_from_slice(&inline.to_le_bytes());
            let callbacks = Cells([0; 16]); // 12 null pointers: no callbacks
            let mut status = 0i32;
            // SAFETY: the game's submit (first bytes checked), as VISE calls
            // it: the request, no callbacks, the status written.
            let id = unsafe {
                let submit: unsafe extern "C" fn(*mut Request, *const u64, *mut i32) -> u32 =
                    std::mem::transmute(base + SUBMIT);
                submit(&mut request, callbacks.0.as_ptr(), &mut status)
            };
            match status {
                5 if id != u32::MAX => {
                    super::info(&format!("scene: the game took the sedan (request {id})"));
                    s.step = Step::Find { at, since: now };
                }
                1 => {} // the queue is busy: again on the next tick
                _ => {
                    super::warn(&format!(
                        "scene: the game refused the sedan (status {status}): given up"
                    ));
                    unsafe { call(base, &SET_MODEL_AS_NO_LONGER_NEEDED, &[SEDAN]) };
                    s.step = Step::Done;
                }
            }
        }
        Step::Find { at: (x, y, z), since } => {
            let [p0, p1] = v3_cells(x, y, z);
            // With the model given, every vehicle of another model is passed
            // over before the search's seat check (which reads a part some
            // vehicles lack: without a model it faults).
            // The search's flags pick which of its checks a vehicle must pass
            // (one is of its seats and occupants); with no model given it
            // reaches a part some vehicles lack. Each of these is tried.
            let mut vehicle: Handle = [0, 0];
            for flags in [70u64, 0, 2, 4, 127, 0x7000] {
                let r = unsafe { call(base, &GET_CLOSEST_VEHICLE, &[p0, p1, f32_cell(40.0), SEDAN, flags]) };
                if exists([r[0], r[1]]) {
                    super::info(&format!("scene: the search found the sedan with flags {flags:#x}"));
                    vehicle = [r[0], r[1]];
                    break;
                }
            }
            if exists(vehicle) {
                let (vx, vy, vz) = coords(vehicle);
                super::info(&format!(
                    "scene: the sedan is at ({vx:.1}, {vy:.1}, {vz:.1}), heading {:.0}: the player goes in, engine and \
                     lights on",
                    heading(vehicle)
                ));
                unsafe {
                    call(base, &SET_MODEL_AS_NO_LONGER_NEEDED, &[SEDAN]);
                    call(
                        base,
                        &SET_PED_INTO_VEHICLE,
                        &[ped[0], ped[1], vehicle[0], vehicle[1], (-1i64) as u64],
                    );
                    call(base, &SET_VEHICLE_ENGINE_ON, &[vehicle[0], vehicle[1], 1, 1, 0]);
                    call(base, &SET_VEHICLE_LIGHTS, &[vehicle[0], vehicle[1], 2]);
                    // A test, not a game: nothing breaks, burns or dies.
                    call(base, &SET_ENTITY_INVINCIBLE, &[vehicle[0], vehicle[1], 1]);
                    call(base, &SET_VEHICLE_CAN_BE_VISIBLY_DAMAGED, &[vehicle[0], vehicle[1], 0]);
                    call(base, &SET_ENTITY_INVINCIBLE, &[ped[0], ped[1], 1]);
                }
                s.step = if SCENE.load(Relaxed) == SCENE_LIGHTS {
                    super::info("scene: parked, lights on: the scene stays so");
                    Step::Parked {
                        vehicle,
                        since: now,
                        view: usize::MAX,
                        view_since: now,
                    }
                } else {
                    Step::Drive {
                        vehicle,
                        phase: 0,
                        since: now,
                    }
                };
            } else if now.duration_since(since) >= GIVE_UP {
                super::warn("scene: the sedan did not appear: given up");
                s.step = Step::Done;
            }
        }
        Step::Drive { vehicle, phase, since } => {
            if !exists(vehicle) {
                super::warn("scene: the vehicle is gone: stopped");
                s.step = Step::Done;
                return;
            }
            // Every tick: the round's view, the camera turned round the car.
            let (_, h, p) = DRIVE_VIEWS[(phase.max(1) as usize - 1) / 4 % DRIVE_VIEWS.len()];
            unsafe { hold_view(base, h, p, &mut s.idle_exits) };
            let driving = phase % 2 == 1;
            // Forward on rounds' first drive, back on their second.
            let speed = if phase % 4 == 1 { drive_speed() } else { -drive_speed() };
            let wait = if driving { DRIVE } else { STOP };
            if now.duration_since(since) >= wait {
                let phase = phase + 1;
                if phase > ROUNDS * 4 {
                    super::info("scene: done");
                    s.step = Step::Done;
                    return;
                }
                let driving = phase % 2 == 1;
                if phase % 4 == 1 {
                    let (name, h, p) = DRIVE_VIEWS[(phase as usize - 1) / 4 % DRIVE_VIEWS.len()];
                    super::info(&format!(
                        "scene: view {name} (camera {h:.0} degrees round, {p:.0} down; driving)"
                    ));
                }
                let inside = unsafe { call(base, &IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) }[0] & 0xff != 0;
                let (x, y, z) = coords(vehicle);
                super::info(&format!(
                    "scene: phase {phase}: {} at ({x:.1}, {y:.1}, {z:.1}) heading {:.0}{}",
                    match (driving, phase % 4 == 1) {
                        (true, true) => "drives forward",
                        (true, false) => "drives back",
                        _ => "stops",
                    },
                    heading(vehicle),
                    if inside {
                        ""
                    } else {
                        " (the player is not in a vehicle)"
                    }
                ));
                if !driving {
                    unsafe {
                        call(
                            base,
                            &SET_VEHICLE_FORWARD_SPEED,
                            &[vehicle[0], vehicle[1], f32_cell(0.0), 0],
                        );
                        call(base, &SET_VEHICLE_FIXED, &vehicle);
                    }
                }
                if !inside {
                    unsafe {
                        call(
                            base,
                            &SET_PED_INTO_VEHICLE,
                            &[ped[0], ped[1], vehicle[0], vehicle[1], (-1i64) as u64],
                        );
                        call(base, &SET_VEHICLE_LIGHTS, &[vehicle[0], vehicle[1], 2]);
                    }
                }
                s.step = Step::Drive {
                    vehicle,
                    phase,
                    since: now,
                };
            } else if driving {
                unsafe {
                    call(
                        base,
                        &SET_VEHICLE_FORWARD_SPEED,
                        &[vehicle[0], vehicle[1], f32_cell(speed), 0],
                    )
                };
            }
            if s.last_said
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1))
            {
                let (x, y, z) = coords(vehicle);
                super::info(&format!(
                    "scene: vehicle at ({x:.1}, {y:.1}, {z:.1}) heading {:.0}",
                    heading(vehicle)
                ));
                s.last_said = Some(now);
            }
        }
        Step::Parked {
            vehicle,
            since,
            mut view,
            mut view_since,
        } => {
            if !exists(vehicle) {
                super::warn("scene: the vehicle is gone: stopped");
                s.step = Step::Done;
                return;
            }
            if view == usize::MAX || now.duration_since(view_since) >= VIEW {
                view = view.wrapping_add(1);
                view_since = now;
                let (name, h, p) = VIEWS[view % VIEWS.len()];
                super::info(&format!(
                    "scene: view {name} (camera {h:.0} degrees round, {p:.0} down)"
                ));
            }
            // Every tick: the camera stays where the view puts it.
            let (_, h, p) = VIEWS[view % VIEWS.len()];
            unsafe { hold_view(base, h, p, &mut s.idle_exits) };
            s.step = Step::Parked {
                vehicle,
                since,
                view,
                view_since,
            };
            // Every 5 s: still in it, still, engine and lights on.
            if now.duration_since(since) < Duration::from_secs(5) {
                return;
            }
            let inside = unsafe { call(base, &IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) }[0] & 0xff != 0;
            unsafe {
                if !inside {
                    call(
                        base,
                        &SET_PED_INTO_VEHICLE,
                        &[ped[0], ped[1], vehicle[0], vehicle[1], (-1i64) as u64],
                    );
                }
                call(
                    base,
                    &SET_VEHICLE_FORWARD_SPEED,
                    &[vehicle[0], vehicle[1], f32_cell(0.0), 0],
                );
                call(base, &SET_VEHICLE_ENGINE_ON, &[vehicle[0], vehicle[1], 1, 1, 0]);
                call(base, &SET_VEHICLE_LIGHTS, &[vehicle[0], vehicle[1], 2]);
            }
            if !inside {
                super::info("scene: the player was put back in the car");
            }
            s.step = Step::Parked {
                vehicle,
                since: now,
                view,
                view_since,
            };
        }
        Step::Done => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_pack_as_the_title_reads_them() {
        let [a, b] = v3_cells(1.0, -2.0, 3.5);
        assert_eq!(v3_of(&[a, b]), (1.0, -2.0, 3.5));
        assert_eq!(f32_cell(7.0) as u32, 7.0f32.to_bits());
        assert!(embeds(
            &[0, 1, 0x77, 0x8a, 0x9d, 0xf6, 0x1f, 0xf1, 0x71, 0x64, 9],
            PLAYER_PED_ID.hash
        ));
        assert_eq!(parse_scene("drive"), Some(SCENE_DRIVE));
        assert_eq!(parse_scene("lights"), Some(SCENE_LIGHTS));
        assert_eq!(parse_scene("x"), None);
    }
}

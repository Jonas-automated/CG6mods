# Lighting lab (game build 1.0.2.1)

A larp mod for testing lighting and ray tracing. It holds the time of day and the weather where you put them, so a
shadow or lighting problem can be looked at under the same sun. With larp's F11 A/B pictures (F10 > Debug), the
"before" and "after" pictures then differ only by the switch you changed.

## Settings

Set them on the launcher's Mods page. The settings apply from the next start; the hotkeys change things while the
game runs.

| Setting | Values | Default |
|---|---|---|
| Time of day | *Game's own*, *Stopped* (the clock stands still wherever it is), or a time from 00:00 to 23:00 (the clock is set to it and kept there) | Game's own |
| Weather | *Game's own*, or Extra sunny, Clear, Clouds, Smog, Foggy, Overcast, Clearing, Rain, Thunder | Game's own |
| Hotkeys | on / off | on |
| Test scene | *Off*, *Night drive* or *Car lights* | Off |

A held time is put back whenever something else moves the clock: a save loading, or a mission or script setting the
time. A held weather is asked for again whenever the game forces another one.

## Test scene

Both scenes make the same car-light scene every run, with nobody at the pad:

1. They wait until the player is in the world (more than 50 m from the origin and still for 5 s), then 15 s more for
   the save to fade in and stream. From then on there is no traffic, moving or parked, so every run has the same cars
   and lights about.
2. They find a level stretch of road near the player: points on rings 10 to 60 m out, each the middle of a strip
   48 m long that is above the sea, below the player and level, and that the game counts as road all along.
3. The game makes a sedan there, facing along the road (its vehicle create queue, as VISE calls it). The player is put
   in its driver's seat, its engine and lights go on, and the car and player can't be hurt.

Then:

- *Night drive* drives it forward at 5 m/s for 3 s, stops for 6 s, drives back and stops: four times. Each round has its
  own view: side, high behind, front quarter, behind. `LIGHTING_LAB_SPEED=<1 to 40>` in the game's environment gives
  another speed in m/s; the car is not steered, so the road must be straight and clear for 3 s of it (at 10 it stays on
  a street, at 20 it left one).
- *Car lights* leaves it parked, lights on, and turns the game's own camera round it, 10 s each: front quarter, front,
  side, high behind and behind. Each round of views is the same in every run, so pictures of one view can be compared
  across runs and settings.

The log says each step, the road found, the car and where it is, and each view. Pictures taken meanwhile can be
matched to it. larp's `tools/rtlab` runs the game with a scene and a pad script that takes the pictures and works the
F10 Debug page's switches.

## Hotkeys

Hold **Ctrl+Shift** and press:

| Key | What it does |
|---|---|
| Insert | Stop the clock where it is, or let it run again |
| Page Up / Page Down | Hold the clock an hour later / earlier |
| Home / End | Hold the clock ten minutes later / earlier |
| Delete | Next weather (after Thunder comes the game's own) |

They work while the game's window has the focus. Each press is written to larp's log.

It only works on game build **1.0.2.1** (BLAKE3 `b99f876b...239e93`). On any other build nothing is read or changed.

## How it works

One hook, at the entry of the game's clock tick, which moves the clock on once a frame.

- **Test scene:** after the tick, the game's own native handlers are called, as a script calls them: the player and
  entity getters, `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD` and `IS_POINT_ON_ROAD` for the road, the model streaming
  natives, `GET_CLOSEST_VEHICLE` (with the sedan's model) to find the car, `SET_PED_INTO_VEHICLE`,
  `SET_VEHICLE_ENGINE_ON`, `SET_VEHICLE_LIGHTS`, `SET_VEHICLE_FORWARD_SPEED`, `SET_ENTITY_INVINCIBLE`, the traffic
  density and clear natives and `_CUT_GAMEPLAY_CAM_TO_RELATIVE_HEADING_AND_PITCH`. The car itself is asked for from
  the game's vehicle create queue's submit, with a request as VISE fills it. Before anything is placed, each handler is
  checked for its native's hash in its code, and the submit for its first bytes.

- **Stopped:** the game's "clock paused" flag is set for the tick's own run and put back when the tick returns. The
  clock stands still, and nothing else in the game sees the flag change.
- **A time:** the clock is also stopped, and after the tick, whenever it is not at the time held, the game's own
  `SET_CLOCK_TIME` function puts it there.
- **Weather:** after the tick, whenever the forced weather is not the one held, the game's own `SET_WEATHER_TYPE`
  function is asked for it, now and persistently, as a mission asks. Going back to *Game's own* lets go of a weather
  this mod forced, through the game's own release.

Before the hook is placed, every address is compared with the game's instructions that use it, and every function
with its first bytes. One difference places nothing, and the log says what it was. The test
`addresses_match_the_retail_exe` runs the same check against an exe: `$env:LARP_TITLE_EXE = "<path>"; cargo test`.

## Known limits

- This is a testing tool: a held time or weather overrides what missions set.
- The game keeps a forced weather in its saves, as it does a mission's. A save made while a weather is held may load
  with it. Set the weather back to *Game's own* (Ctrl+Shift+Delete until the log says so) before saving.
- larp's weather fix (`LARP_WEATHER_FIX`) lets go of a weather that has been forced for a whole in-game day. This mod
  then asks for it again.
- The weather names are those the game's code is known to use. On start the log says which of them the game has. A
  name it does not have is skipped, and the log says so.

## Log

Lines under `lighting-lab` in larp's log:
- what was placed, or why nothing was;
- `the game has N weather types; of this mod's: ...`;
- one line for each hotkey press;
- `scene: ...` lines: the player in the world, the road found, the car asked for and found, then each round and the
  car's place every second (*Night drive*) or each view (*Car lights*).

## Credits

The clock, weather and scene natives, the paused flag and the natives' implementations and handlers come from VISE's research of build
1.0.2.1 ([letilav0/VISE](https://github.com/letilav0/VISE), MIT): `docs/re-deep/weather-time-water-1.0.2.1.md` and
`docs/natives-verified-1.0.2.1.md`. The clock and weather layouts follow larp's `weather.rs`. The hook and the code
are this project's own; no code was taken from VISE.

# Keyboard and mouse

A larp mod. It lets you play with the keyboard and mouse, two ways:

- **truekeys** (game build **1.0.2.1**, the default there): [truekeys](https://github.com/FiveNine/truekeys)
  0.6.2, built into the mod. Each key sends the game's **own control actions** for what the player is
  doing (on foot, aiming, each kind of vehicle, menus, the map), instead of pretending to be a
  controller. The mouse turns the cameras inside their own update (1:1), points at the weapon wheel,
  and works the menus, the settings and the map; prompts show **keycaps**; 1-6 pick weapon slots; a
  meter sets trigger pressure; a controller still works and takes over when you touch it.
- **Keys as a pad** (any build, and the `controls` setting's other choice): the keys, mouse buttons and
  wheel press the controller's buttons, triggers and left stick as `bindings.ini` says, and the mouse
  looks around (1:1 on 1.0.2.1, the right stick elsewhere).

Turn it on on the launcher's **Settings > Mods** page. It needs a larp with keyboard and mouse pads from
mods (API 1 hosts with `set_keys_pad`); an older larp refuses the mod and says so in the log.

## Settings

Set on the launcher's Mods page; read once when the game starts.

- **Controls** (`controls`, default `truekeys`): `truekeys` on 1.0.2.1 (other builds fall back to the
  pad), or `pad` everywhere.
- **Mouse sensitivity (pad)** (`sensitivity`, default 1x): a multiple (0.5x to 3x) of the sensitivity in
  `bindings.ini`.
- **Invert mouse Y (pad)** (`invert_y`, default off): moving the mouse up looks down. `InvertY = 1` in the
  file does the same.
- **1:1 mouse aim (pad)** (`native_aim`, default on): off makes the mouse the right stick on every build.
  `NativeAim = 0` in the file does the same.

truekeys has its own mouse settings (sensitivity, aim, vehicle and vertical sensitivity, invert, scope
zoom, vehicle camera auto-centre, wheel) under `[mouse]` in `truekeys.ini`.

## truekeys

**Bindings.** `truekeys.ini` in the mod's folder. The mod writes the default one the first time the game
starts; changes apply **within a second** while the game runs, except `[native]` lines (change those with
the game closed). The file's header documents its format; [truekeys' README](../../vendor/truekeys/UPSTREAM-README.md)
has the default layout of each state and what the keys can do (`tap:`, `toggle:`, `layer:`, `level:`,
`weapon:`...). `truekeys-status.txt` beside it says whether the last read had problems. truekeys' own app
(its Bindings tab, presets) is not part of the mod: edit the file. A mod update does not change your
`truekeys.ini`; delete it to get the new defaults.

Highlights of the default layout: `W A S D` move, the mouse looks, right mouse aims, left mouse fires,
`Tab` held is the weapon wheel (the mouse points at a slot), `1`-`6` weapon classes, `Q` cover (in a
vehicle: the vehicle / radio menu), left `Alt` the trigger pressure meter, `Esc` the pause menu. On menus the item under the mouse gets
the focus and a click picks it; on the map a click sets a waypoint and a drag moves it.

**Logs.** With `log = on` under `[options]`, truekeys writes `truekeys.log` and `truekeys-run<N>.log` in
the mod's folder (the newest 10 kept). Off by default; `truekeys.log` still appears when truekeys cannot
start at all, saying why. **F11** dumps the game's controls and menus and **F8** records input, also into
the mod's folder (for finding things out).

**Controller.** `host_pad = auto` (the default): press a button on a controller and it has the game until
you touch the keyboard or mouse again. `ignore` never lets a controller through.

**When it does not start**, the mod falls back to keys as a pad and says why in larp's log:

- not game build 1.0.2.1 (truekeys uses fixed addresses of that build, and checks its PE header too);
- truekeys is also installed on its own in the game's folder (its stand-in
  `amd_fidelityfx_loader_xbox.dll`, with the game's kept as `amd_fidelityfx_loader_xbox_original.dll`):
  two copies would hook the same code. Uninstall it with truekeys' app, or set `controls` to `pad`.

While truekeys runs, the mod sets larp's keyboard pad to one that presses nothing, so larp's own key table
stays off and keys only do what `truekeys.ini` says. If prompts show controller buttons or two kinds of
keycaps, the host is replacing prompts too: switch that off in the host.

## Keys as a pad

### Bindings

`bindings.ini` lives in the mod's folder. If it is not there, the mod writes the default one (below) the first time
the game starts; change it and restart the game. A line that does not read is skipped, with a warning in the game's
log, and the rest of the file still counts. The format and the key names are
[vodka](https://github.com/skuza-oss/vodka)'s: one `Target = Key, Key` per line, `#` for a comment, `none` to unbind.

- **Targets**: pad buttons `A B X Y LB RB LS RS Menu View DpadUp DpadDown DpadLeft DpadRight`, triggers `LT RT`,
  the left stick `MoveUp MoveDown MoveLeft MoveRight`, the right stick `LookUp LookDown LookLeft LookRight`.
- **Keys**: letters, digits, `Shift Ctrl Alt Space Enter Esc Tab Backspace CapsLock`, arrows, `F1`..`F12`,
  `Num0`..`Num9`, `Home End PageUp PageDown Insert Delete`, punctuation (`Comma Period Slash Semicolon Quote
  LBracket RBracket Backslash Grave Minus Equals`), any virtual key as `0x..`, the mouse's `Mouse1` (left),
  `Mouse2` (right), `Mouse3` (middle), `Mouse4` and `Mouse5` (side buttons), and `WheelUp` / `WheelDown` (each
  notch is one short press).
- **Other lines**: `Sensitivity` (the stick look's), `AimSensitivity` (radians per mouse count of the 1:1 aim,
  default 0.0015), `NativeAim`, `InvertY`, `Sprint` (keys) with `SprintMode` (`tap`, `holda`, `click`, `hold`:
  while moving with one held, the pad sprints the way a pad would), and `RightStickMouse` (hold, default `Alt`: the
  mouse becomes a steady right stick, for lock picking and the like).

Default layout (what each pad button does is the game's own: the keys press the pad's buttons, so `Tab` on `LB`
is the weapon wheel, `Esc` on `Menu` the pause menu, and so on):

| Pad | Keys and mouse |
|---|---|
| Move | `W` `A` `S` `D` |
| Look | the mouse (`I` `J` `K` `L` as right stick keys) |
| RT | left mouse button |
| LT | right mouse button |
| A | `Shift`, `Enter` |
| B | `R`, `Backspace` |
| X | `Space`, `X` |
| Y | `F` |
| LB | `Tab` |
| RB | `Q`, mouse side button 2 |
| LS (stick click) | `Ctrl` |
| RS (stick click) | `C`, middle mouse button |
| Menu | `Esc` |
| View | `V` |
| D-pad up / down / left / right | `Up` / `Down` / `Left` / `E` and `Right` |
| Mouse as a steady right stick (hold) | `Alt` |
| Free the mouse (toggle) | `F6` |

The mouse buttons are the physical ones: swapping them in Windows does not change `Mouse1` and `Mouse2`.

### The mouse

- While the game window has the focus and the game is in the world, the cursor is hidden and kept inside the
  window, and the mouse's motion, buttons and wheel are the game's.
- It lets go on the game's pause, frontend, shop and modal screens (checked on 1.0.2.1 only; on other builds it is
  taken whenever the window has the focus), while larp's F10 menu is open, when the window loses the focus, and
  while **F6** has freed it. While it is let go the mouse presses nothing and looks nowhere.
- On the weapon wheel (the HUD's quick select) and in the lock-pick and hotwire minigames, where the title locks the
  camera, the mouse is a steady right stick that stays where you leave it.

### Not supported yet (in this mode)

Everything below is what truekeys does on 1.0.2.1.

- The mouse as a pointer on the game's menus and the map (vodka's map and menu hooks). The keyboard works on menus
  as the bindings say; the mouse only looks and clicks in the world.
- vodka's control-system bridge (`NativeActions`): the wheel switching weapons on foot, headlights tap, quick
  throw, dive, vehicle drive-by aim, horn, handbrake and aircraft keys. Those lines of a vodka `bindings.ini` are
  noted in the log and ignored.
- PC key-cap button prompts (the game keeps showing pad buttons), vehicle auto-centre, and vodka's F10 rebinding
  screen: edit `bindings.ini` and restart.
- Left-handed (swapped) mouse buttons, tablets and other absolute pointers.

## How it works

**truekeys.** On 1.0.2.1 `init` checks the build (larp's id and the PE header's time stamp and size), puts
the icon library (`input_icons_truekeys.gfx`, embedded in the DLL) in the mod's folder, and starts
truekeys' runtime there, as its stand-in DLL would: the Windows functions it needs, the keycap prompts
(it serves its icon library to the UI movies that ask for the game's), and, on the game's first UI file
lookup, the controls. Those attach the game's own keyboard device to the player's controls, give each
action its key, and redirect the call sites of the cameras' look input, the menus, the world map, the
weapon equip and the action readers, each checked against its bytes first. truekeys' code is in
`vendor/truekeys` with a few small patches (see its `PORT.md`): built into an ordinary DLL, with its files in
the mod's folder.

**Keys as a pad.** larp polls the mod about every 8 ms (`KeysPad`); what the mod writes is pressed on every pad the game sees (a button
if either presses it, a trigger or stick the mod holds away from zero takes its value). The keys are read with
`GetAsyncKeyState` while a window of the game has the focus. The mouse is read through Raw Input on a thread of the
mod's own (a message-only window, `RIDEV_INPUTSINK`), so counts arrive as the mouse reports them; a click shorter
than one poll is still seen, and each wheel notch presses its key for about 70 ms.

On 1.0.2.1 the mod hooks the game's `look_pull` (title+0xe4e3d0) and, when it returns, adds the mouse's counts,
scaled by the sensitivity and the camera's own zoom, to the heading and pitch it just filled in. It reads the
title's pause, frontend, HUD and modal state to know the menus. Before it hooks or reads anything it compares
every instruction of the title that touches what it depends on with 1.0.2.1's; one difference and it places
nothing (the mouse is then the right stick, and the log says why). The title's memory is read with
`ReadProcessMemory` on the process itself, so a stale pointer reads as a failure, not a crash. The cursor is hidden
by a window procedure the mod puts on the game's window, which answers `WM_SETCURSOR` over the client area with no
cursor while the mouse is captured and passes everything else on.

## Credits

truekeys is [FiveNine/truekeys](https://github.com/FiveNine/truekeys) 0.6.2 (GPL-3.0-only), vendored in
`vendor/truekeys`; its icon library uses Kenney's "Input Prompts" pictures (CC0) and its meter DejaVu Sans
Bold outlines (see its `THIRD-PARTY.md`). The pad mode is ported from [skuza-oss/vodka](https://github.com/skuza-oss/vodka) (GPL-3.0): `mouselook.rs` (the look hook, its
byte-level addresses, the screen and weapon wheel checks, the raw input thread, the camera lock detection) and
`gameinput/mnk.rs` (the bindings format and key names, the default layout, the mouse as a stick, the wheel as
presses, sprint). vodka's own code is a port of Darner's `mnk.rs` and `mousehook.rs` (v2026.12.04.01); Darner found
the look and the title's globals. The mod is GPL-3.0-only, like truekeys.

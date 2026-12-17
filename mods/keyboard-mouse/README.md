# Keyboard and mouse

A larp mod. It lets you play with the keyboard and mouse: keys, mouse buttons and the wheel press the controller's
buttons, triggers and left stick as `bindings.ini` says, and the mouse looks around. On game build **1.0.2.1** the
mouse aims **1:1**, straight into the camera's own look, not through the right stick; everywhere else (other builds,
the weapon wheel, lock picking and hotwiring, or with the setting off) it is the right stick.

The pad part works on **any game build**; the 1:1 aim and the menu check only work on 1.0.2.1 and place nothing
unless every byte they depend on is what that build has.

Turn it on on the launcher's **Settings > Mods** page. It needs a larp with keyboard and mouse pads from mods
(API 1 hosts with `set_keys_pad`); an older larp refuses the mod and says so in the log.

## Settings

Set on the launcher's Mods page; read once when the game starts.

- **Mouse sensitivity** (`sensitivity`, default 1x): a multiple (0.5x to 3x) of the sensitivity in `bindings.ini`.
- **Invert mouse Y** (`invert_y`, default off): moving the mouse up looks down. `InvertY = 1` in the file does the same.
- **1:1 mouse aim** (`native_aim`, default on): off makes the mouse the right stick on every build. `NativeAim = 0` in
  the file does the same.

## Bindings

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

## The mouse

- While the game window has the focus and the game is in the world, the cursor is hidden and kept inside the
  window, and the mouse's motion, buttons and wheel are the game's.
- It lets go on the game's pause, frontend, shop and modal screens (checked on 1.0.2.1 only; on other builds it is
  taken whenever the window has the focus), while larp's F10 menu is open, when the window loses the focus, and
  while **F6** has freed it. While it is let go the mouse presses nothing and looks nowhere.
- On the weapon wheel (the HUD's quick select) and in the lock-pick and hotwire minigames, where the title locks the
  camera, the mouse is a steady right stick that stays where you leave it.

## Not supported yet

- The mouse as a pointer on the game's menus and the map (vodka's map and menu hooks). The keyboard works on menus
  as the bindings say; the mouse only looks and clicks in the world.
- vodka's control-system bridge (`NativeActions`): the wheel switching weapons on foot, headlights tap, quick
  throw, dive, vehicle drive-by aim, horn, handbrake and aircraft keys. Those lines of a vodka `bindings.ini` are
  noted in the log and ignored.
- PC key-cap button prompts (the game keeps showing pad buttons), vehicle auto-centre, and vodka's F10 rebinding
  screen: edit `bindings.ini` and restart.
- Left-handed (swapped) mouse buttons, tablets and other absolute pointers.

## How it works

larp polls the mod about every 8 ms (`KeysPad`); what the mod writes is pressed on every pad the game sees (a button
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

Ported from [skuza-oss/vodka](https://github.com/skuza-oss/vodka) (GPL-3.0): `mouselook.rs` (the look hook, its
byte-level addresses, the screen and weapon wheel checks, the raw input thread, the camera lock detection) and
`gameinput/mnk.rs` (the bindings format and key names, the default layout, the mouse as a stick, the wheel as
presses, sprint). vodka's own code is a port of Darner's `mnk.rs` and `mousehook.rs` (v2026.12.04.01); Darner found
the look and the title's globals. GPL-3.0, like the code it comes from.

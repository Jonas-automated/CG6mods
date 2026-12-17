# PlayStation controllers

A larp mod. It lets PS4 **DualShock 4** and PS5 **DualSense** controllers work in the game by reading them straight
from Windows HID, with no Steam Input, DS4Windows or SDL3 needed. Plug the pad in or pair it over Bluetooth and it
appears as a controller; the game's rumble goes to its motors.

It hooks no game code, so it works on **any game build**.

## Pads

| Pad | USB | Bluetooth |
|---|---|---|
| DualShock 4 (both revisions, CUH-ZCT1 and CUH-ZCT2) | yes | yes |
| DualShock 4 USB wireless adapter | yes | |
| DualSense | yes | yes |
| DualSense Edge | yes | yes |

Several pads can be connected at once. New pads are picked up within a second or so, and unplugging or switching a
pad off is handled quietly (the pad's slot is freed). larp gives these pads only the controller slots its own
XInput/SDL pads leave free.

Buttons: cross = A, circle = B, square = X, triangle = Y, options = Menu, share/create = View, touchpad click = View,
L1/R1 are the shoulders, L3/R3 the stick clicks. L2/R2 are the triggers. The PS button and the mute button have no
console equivalent and are ignored. A DualSense trigger counts as fully pressed at 95% of its travel, since many stop
short of the end.

## Settings

Set on the launcher's Mods page; read once when the game starts.

- **Rumble** (`rumble`, default on): send the game's vibration to the controller's motors.
- **Light bar** (`lightbar`, default *Blue*): *Blue* sets a steady blue when the pad connects, *Off* turns the light
  bar off. The pad's own colour comes back when it is switched off or loses power.

## Not supported yet

- Adaptive triggers and the PS5 trigger effects (they need larp-side support for the game's trigger feedback).
  The mod only clears any trigger effect another program left on a DualSense when it connects.
- USB audio haptics and the speaker.
- The touchpad as a mouse or map control (only its click is a button), motion sensors, and button prompts.
- larp's own settings menu, F10 and input statistics.

## Caveats

- Do not also run **Steam Input**, **DS4Windows** or an **SDL3.dll** that reads the same pad: it can show up twice.
  Turn one of them off. (If the pad is presented as an Xbox controller by a remapper, larp's own XInput reading of
  it is used and this mod is not needed.)
- It needs a larp with **mod controller support**. A larp from before that (API 1 hosts without `add_pads`) refuses
  the mod: its `init` returns false and the log says so.
- A pad that was last left with a light bar colour keeps it after the game exits.
- Not tested against every pad revision: if one does not show up, the game's log says what the mod found.

## How it works

A scan thread lists the HID devices every second and opens the Sony ones (vendor `0x054C`; DualShock 4 `0x05C4`,
`0x09CC` and the adapter `0x0BA0`; DualSense `0x0CE6` and Edge `0x0DF2`). Each pad gets a reader thread that keeps
the pad's latest state in a shared list; larp's `poll` just copies that list, and `rumble` hands the motor speeds to
the pad's reader, which sends them as an output report (with the CRC-32 that Bluetooth reports carry) between input
reports. Over Bluetooth the mod asks for the calibration report, which switches a pad from its short reports to the
full ones. A pad seen over both USB and Bluetooth is opened once, by its Bluetooth address. The pad's id is a hash of
its device path.

## Credits

Ported from upstream [larpcity/larp](https://github.com/larpcity/larp)'s native PlayStation reader
(`gameinput/playstation.rs`), whose DualShock 4 reading and rumble reports are from
[VIscosity](https://github.com/FrancescoGelosoEterea/VIscosity)'s `hid.rs` (by marquezini). The report layouts are
the ones Linux's `hid-playstation` and `hid-sony` drivers use. GPL-3.0, like the code it comes from.

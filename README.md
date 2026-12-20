# CG6mods

A collection of native mods for larp, the layer that runs GTA VI (game build 1.0.2.1) on Windows.
Each mod is a small DLL plus a `mod.toml` manifest; the launcher lists the mods it finds in its mods folder
on **Settings > Mods**, where each one can be turned on and set up.

> Mods are programs that run inside the game. Only install mods from people you trust.

## Mods

| Mod | What it does | Game build |
|---|---|---|
| [criminal-profile](mods/criminal-profile/README.md) | Crimes stop lowering Jason's and Lucia's criminal profile, or the profile is frozen. | 1.0.2.1 |
| [playstation-pads](mods/playstation-pads/README.md) | PS4 DualShock 4 and PS5 DualSense controllers over USB or Bluetooth, with rumble. | any |
| [lighting-lab](mods/lighting-lab/README.md) | Holds the time of day and the weather still (settings and Ctrl+Shift hotkeys), for testing lighting and ray tracing. | 1.0.2.1 |
| [keyboard-mouse](mods/keyboard-mouse/README.md) | Keyboard and mouse controls: truekeys' native controls on 1.0.2.1 (the game's own actions, mouse in menus and the map, keycap prompts); keys as a pad elsewhere. | any (truekeys: 1.0.2.1) |

## Installing a mod

1. Download the mod's zip from [Releases](../../releases), or build it (below).
2. Unzip it into the launcher's mods folder, so that each mod has its own folder
   (`<mods folder>\criminal-profile\mod.toml`). The folder is set on **Settings > Mods** in the launcher.
3. In the launcher, click **Rescan**, turn the mod on and choose its settings, then start the game.

The game's log says, for each mod, whether it was loaded or why it was skipped (a mod made for another game
build, or for another version of the mod API, is not loaded).

## Building

Needs a Rust toolchain (edition 2024, Rust 1.88 or newer) on Windows.

```powershell
cargo test
.\package.ps1                         # builds every mod, assembles dist\<id>\
.\package.ps1 -Zip                    # also dist\<id>-<version>.zip
.\package.ps1 -Install "<mods folder>"  # also copies each dist\<id> there, replacing the old one
```

## Repository layout

| Path | What |
|---|---|
| `mods/<id>/` | One mod: `Cargo.toml`, `mod.toml`, `README.md`, `src/lib.rs`. Every folder here is built. |
| `api/` | `larp-mod-api`, the contract with larp: a copy of the crate in the larp repository (see [api/README.md](api/README.md)). |
| `vendor/truekeys/` | [truekeys](https://github.com/FiveNine/truekeys), vendored for keyboard-mouse, with its own workspace (see [PORT.md](vendor/truekeys/PORT.md)). |
| `template/` | What `new-mod.ps1` copies for a new mod. |
| `package.ps1` | Builds and packages the mods. |
| `new-mod.ps1` | Makes a new mod from the template. |
| `sync-api.ps1` | Brings `api/` up to date with larp's crate. |

## Writing a mod

```powershell
.\new-mod.ps1 -Id my-mod -Name "My mod" -Author "you"
```

This makes `mods/my-mod` with a manifest, a toggle setting and an `init` that does nothing yet. Then:

- `init(m: Mod) -> bool` runs once, before any game code runs: the only time to place hooks
  (`m.hook_entry`, `m.redirect_call`, `m.patch_bytes`, `m.after_stub`). Return `false` if the mod could not do
  what it is set to, after saying why with `m.error`.
- Check every byte you hook or depend on (`m.image_bytes`) against the game build, and place nothing if one differs.
  `criminal-profile` shows the pattern.
- Hook routines run on the game's threads: keep them short and never panic in them.
- Settings are declared in `mod.toml` (`kind = "choice"` with `choices`, or `kind = "toggle"`) and read with
  `m.setting("key")`; the launcher shows them and passes them in.
- Add the mod to the table above.

larp's own `docs/mods.md` describes the contract in full.

## Releases

Pushing a tag `<id>-v<version>` (for example `criminal-profile-v0.1.0`, matching the version in its `mod.toml`)
builds everything and publishes that mod's zip as a release.

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)), the same as larp, whose code the API and the mods derive from.

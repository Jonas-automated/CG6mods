# truekeys, vendored

[FiveNine/truekeys](https://github.com/FiveNine/truekeys) **0.6.2** (commit
`4393c80e61ec52fd7d9274233110d6dc6c7fcabd`), GPL-3.0-only. `mods/keyboard-mouse` links it and
starts it from the mod's `init` on game build 1.0.2.1 (`mods/keyboard-mouse/src/truekeys.rs`).
Upstream's README is [UPSTREAM-README.md](UPSTREAM-README.md): what the controls do, the
`truekeys.ini` format, the default layouts.

## What is here

Only what the runtime needs to build, its tests, and the sources of what it embeds:

| Path | From upstream |
|---|---|
| `crates/host`, `crates/controls`, `crates/runtime` | as they are, but for the patches below |
| `config/truekeys.ini` | the default bindings (embedded; written to the mod's folder when missing) |
| `data/actions.tsv` | the game's action table (embedded) |
| `assets/` | the keycap, Kenney and meter pictures (`glyphs.bin` and the meter movie are embedded) |
| `tools/build_icon_library.py`, `tools/build_meter_movie.py` | what builds the icon library and the meter |
| `out/input_icons_truekeys.gfx` | built here by `build_icon_library.py` (Python 3, Pillow); the mod embeds it |
| `docs/research` | upstream's notes on the game's control system |
| `LICENSE`, `THIRD-PARTY.md` | as they are |
| `Cargo.toml` | upstream's workspace, without its `[profile]`s |

Left out: the installer and bindings editor app (larp's launcher installs the mod; edit
`truekeys.ini` by hand), the older patcher and `ini_upgrade.py`, `config/previous/`, the control
map page and images, `.cargo/`.

## Patches

Each one is marked `larp-mods port` in the code.

- `crates/runtime/Cargo.toml`: `crate-type = ["rlib"]` (upstream: `cdylib`), and a `larp-mod`
  feature (which turns on truekeys-host's).
- `crates/host/Cargo.toml`, `crates/host/src/lib.rs`: with `larp-mod`, no `mem.rs`, the stand-ins
  for the C runtime (`memcpy`, `__chkstk`, a personality routine that handles nothing...) a DLL with
  no C runtime needs. Linked into the mod's DLL they would take the real ones' place for all of it.
- `crates/runtime/build.rs`: with `larp-mod`, none of the freestanding DLL's link flags
  (`/NODEFAULTLIB`, `/NOENTRY`), which would otherwise reach the mod's DLL.
- `crates/runtime/src/lib.rs`: with `larp-mod`, no `#[global_allocator]` or `#[panic_handler]`
  (the mod's DLL has std's), and `start_in(image_base, dir)`: the stand-in's start, with truekeys'
  files in `dir`.
- `crates/host/src/sys.rs`: `set_dir`, so `exe_dir` (where truekeys reads and writes all its files)
  answers the mod's folder instead of looking for the game's.

## Updating

1. Clone the new upstream release next to this repository.
2. Copy `crates/{host,controls,runtime}`, `config/truekeys.ini`, `data/actions.tsv`, `assets/`,
   the two tools, `docs/research`, `LICENSE` and `THIRD-PARTY.md` over these, and its README over
   `UPSTREAM-README.md`.
3. Put the patches above back (search the old copy for `larp-mods port`), and the version and commit
   here and in `Cargo.toml`.
4. `python -I tools/build_icon_library.py --out out` here (or in the clone, then copy
   `out/input_icons_truekeys.gfx`).
5. Check the supported build has not changed (`BUILD_TIME_STAMP`, `BUILD_IMAGE_SIZE`,
   `BUILD_IMPORT_DIR` in `crates/runtime/src/standin.rs` against `mods/keyboard-mouse/src/truekeys.rs`
   and `start_in`).
6. Tests (as CI): `cargo test --manifest-path vendor/truekeys/Cargo.toml -p truekeys-controls
   -p truekeys-runtime`. truekeys-host's own tests run on Linux upstream and crash on a Windows host,
   with or without the patches.
7. Raise the mod's version. A user's `truekeys.ini` is not upgraded: new default bindings reach those
   who delete theirs (upstream's installer merges them; larp's launcher does not).

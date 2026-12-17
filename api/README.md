# larp-mod-api (copy)

The contract between larp and the mods in this repository: the `Host` table a
mod's DLL is given, the `larp_mod!` macro for its two exports, and the
`mod.toml` manifest format.

This folder is a copy of `crates/larp-mod-api` in the larp (CarGame6)
repository, which is private, so that this repository builds on its own.
Only `src/` is copied; `Cargo.toml` here is this repository's.

**Never change `src/` here.** Change the crate in larp, then bring it over:

```powershell
.\sync-api.ps1 -Larp ..\larp          # copy larp's src/ over this one
.\sync-api.ps1 -Larp ..\larp -Check   # only say whether they differ
```

A mod built against one `API_VERSION` is refused by a larp that has another,
so after a sync that raises it, rebuild and re-release every mod.

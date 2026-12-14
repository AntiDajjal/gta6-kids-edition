# GTA VI Kids Edition (Under-18 Fursuit Mode)

A lightweight, **single-file, zero-UI, pure-backend** native mod for **GTA VI `1.0.2.1`** (LarpCity & VODKA) that automatically swaps **Lucia, Jason, every human NPC, and every cutscene character** into **Chase (Fox Fursuit)** and **Apex (Lioness Fursuit)** directly inside RAGE9 before rendering.

---

## Features

- **1-File Drop-In (`GTA6KidsEdition.dll`)** — No menus, no hotkeys, no `dxgi.dll` proxy, no config files, no D3D12/UI hooks.
- **Active by Default from the Backend (Zero Render Wait)** — Hooks RAGE9's ped factory (`BUILD_PED`) and outfit pipeline (`APPLY_OUTFIT`) directly at boot so characters are constructed in fursuits *before* their first frame renders:
  - **Lucia & Female NPCs** → **Apex (Lioness Fursuit)**
  - **Jason & Male NPCs** → **Chase (Fox Fursuit)**
  - **Special / Ambiguous Human MetaPeds** (dancers, club NPCs, story actors) → deterministic Chase / Lioness mix
  - **Wildlife & Animals** (261 excluded animal hashes) → stay real animals!
- **Works in Cutscenes, Vehicles, Interiors & Missions** — Built-in 3-layer Cutscene Headgear & Costume Shield (`0x006e_8df0`, `0x027a_b720`, `0x027a_b790`) prevents cutscenes, cars, and story scripts from stripping or hiding Chase/Lioness heads or suits.
- **Zero Save Corruption & Instant Uninstall** — Intercepts visual archetype handles without corrupting your MetaPed wardrobe save table. Delete `GTA6KidsEdition.dll` to return to 100% vanilla GTA VI instantly.
- **Coexistence Friendly** — Never touches `dxgi.dll` (works alongside OptiScaler, AMDNR, ReShade, etc.). Automatically skips launcher processes (`vodka-launcher.exe`, `larp-launcher.exe`) and stands down cleanly if another protagonist-swap mod already hooked `APPLY_OUTFIT`.

---

## Installation

1. Download **`GTA6KidsEdition.dll`** from the [Releases](https://github.com/AntiDajjal/gta6-kids-edition/releases/latest) page.
2. Drop the single file into your port's `mods\` folder:
   - **VODKA:** `Vodka\mods\GTA6KidsEdition.dll`
   - **LarpCity:** `Larp\mods\GTA6KidsEdition.dll`
3. Launch the game — everyone (players, pedestrians, beaches, clubs, and cutscenes) is automatically in Chase & Lioness fursuits!

> **Note:** Do not run simultaneously with another mod that hooks `APPLY_OUTFIT`/`BUILD_PED` (such as M0 Mod Menu or `protagonist-swap.dll`). If you already use M0 Mod Menu, you can use its built-in Crowd Fursuit Mode instead; use `GTA6KidsEdition.dll` as a standalone single-file drop-in.

---

## Uninstall

Delete `GTA6KidsEdition.dll` from your `mods\` folder.

---

## Building from Source

Requires Rust `1.88+` (`x86_64-pc-windows-msvc`):

```cmd
Build-KidsEdition.cmd
```

Output: `target\release\GTA6KidsEdition.dll`

---

## License

GPL-3.0-or-later

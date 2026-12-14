# GTA VI Kids & Halal Edition (Under-18 / Muslim-Friendly Fursuit Mode)

A lightweight, **single-file, zero-UI, pure-backend** native mod for **GTA VI `1.0.2.1`** designed for **Muslim players (Halal / modest full-coverage mode), families, streamers, and under-18 / kids-safe gameplay**.

Automatically replaces **Lucia, Jason, every human NPC (beaches, bars, clubs, streets, interiors), and every cutscene character** with full-coverage **Chase (Fox Fursuit)** and **Apex (Lioness Fursuit)** models directly inside RAGE9 **before rendering** — working automatically across **all ports and all mods**.

---

## Screenshots

### Custom Vice City Cat & Fox Family Title / Loading Screens (Built-In!)
| Ocean Drive Sunset Loading Art | Twilight Waterfront Loading Art |
| :---: | :---: |
| ![Cat Family Loading Screen 1](screenshots/loading-screen-1.jpg) | ![Cat Family Loading Screen 2](screenshots/loading-screen-2.jpg) |

### Live In-Game Gameplay & Cutscenes
| Bar & Interiors (Chase & Crowd) | Packed Bar (Chase + Apex Lioness) | Story Missions & Cutscenes |
| :---: | :---: | :---: |
| ![Chase in Bar](screenshots/bar-chase.jpg) | ![Full Fursuit Crowd](screenshots/bar-crowd.jpg) | ![Raceway Introduction Mission](screenshots/raceway-mission.jpg) |

---

## Why Use Kids & Halal Edition?

- **Halal / Modest & Family-Friendly Coverage** — Eliminates revealing outfits, swimwear, club/bar attire, and immodest NPCs across Vice City by giving every human character full head-to-toe Chase (Fox) or Apex (Lioness) fursuits.
- **Built-In Cat & Fox Family Title & Loading Screen Replacement** — Replaces GTA VI's title screen characters (keeping the bottom menu buttons visible & clickable!) and full-screen loading slides with two custom Vice City painterly Cat & Fox Family artworks + animated sunset progress bar, fading out smoothly the instant gameplay starts. Uses a zero-DX12-hook click-through layered surface (`0%` GPU in-game; press `Pause/Break` anytime on the title screen to peek/toggle).
- **1-File Drop-In (`GTA6KidsEdition.dll`)** — Zero menus, zero hotkeys, zero `dxgi.dll` proxy, zero config files, zero D3D12/UI overhead.
- **Zero Render Wait (100% Backend Native)** — Hooks RAGE9's ped factory (`BUILD_PED`) and outfit pipeline (`APPLY_OUTFIT`) at boot so characters are constructed in fursuits *before* their first rendered frame:
  - **Lucia & Female NPCs** → **Apex (Lioness Fursuit)**
  - **Jason & Male NPCs** → **Chase (Fox Fursuit)**
  - **Special / Ambiguous Human MetaPeds** (dancers, club NPCs, story actors) → deterministic Chase / Lioness mix
  - **Wildlife & Animals** (261 excluded animal hashes) → stay real animals!
- **Works in Cutscenes, Vehicles, Interiors & Missions** — Built-in 3-layer Cutscene Headgear & Costume Shield (`0x006e_8df0`, `0x027a_b720`, `0x027a_b790`) prevents cutscenes, cars, and story scripts from stripping or hiding fursuit heads or bodies.
- **Auto-Applies Across ALL Ports & ALL Mods** — Uses universal x64 `E8`/`E9` chain-hooking and port-agnostic RAGE9 base discovery so it automatically works with:
  - **All GTA VI `1.0.2.1` Ports:** **VODKA**, **LarpCity**, **Slaktarn**, and custom forks/launchers.
  - **All Mods:** **M0 Mod Menu**, **OptiScaler**, **AMDNR**, **ReShade**, **Menyoo**, `protagonist-swap.dll`, and other native `mods\*.dll` plugins — chains cleanly onto existing hooks without conflicts or double-hook crashes!
- **Zero Save Corruption & Instant Uninstall** — Never corrupts your MetaPed wardrobe save table. Delete `GTA6KidsEdition.dll` anytime to return to 100% vanilla GTA VI.

---

## Installation (Works on Every Port)

1. Download **`GTA6KidsEdition.dll`** from the [Latest Release](https://github.com/AntiDajjal/gta6-kids-edition/releases/latest).
2. Drop **`GTA6KidsEdition.dll`** into the **`mods\` folder directly beside `vodka.exe` or `larp.exe`** (NOT the root `GTA VI\mods\` Lua script folder!):
   - **VODKA:** `Vodka\mods\GTA6KidsEdition.dll` *(in VODKA Launcher, click **Mods -> Open folder** to open this exact directory)*
   - **LarpCity:** `Larp\mods\GTA6KidsEdition.dll`
   - **Any other GTA VI 1.0.2.1 port:** `<PortExeFolder>\mods\GTA6KidsEdition.dll`
3. Launch the game normally (with or without M0 Mod Menu, OptiScaler, ReShade, trainers, etc.) — Kids & Halal Edition activates automatically from frame 0!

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

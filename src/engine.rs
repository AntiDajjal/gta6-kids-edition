//! Pure-backend GTA VI 1.0.2.1 Chase (Fox) & Apex (Lioness) global fursuit engine.
//!
//! Zero menus, zero DX12/UI hooks, zero waiting for render:
//! - Hooks RAGE9's `BUILD_PED` (`0x00dc_3fb0`) and `APPLY_OUTFIT` (`0x0277_8520`) directly so
//!   Lucia, Jason, every human NPC, and every cutscene character is constructed in a Chase or
//!   Lioness fursuit BEFORE their first rendered frame.
//! - Protects all fursuit heads/masks/costumes across cutscenes, vehicles, interiors, and story
//!   scripts via `0x006e_8df0`, `0x027a_b720`, and `0x027a_b790`.
//! - Excludes wildlife / animals (`catalog::ANIMAL_MODEL_HASHES`) so real animals stay animals.

use crate::catalog;
use std::time::{Duration, Instant};

/// Lucia (`player_zero` / `protag_model_hash_0`, Female) -> Apex (Lioness Fursuit).
pub const LUCIA_KEY: u64 = 0x6b13_b6b4_3f95_9856;
/// Jason (`player_one` / `protag_model_hash_1`, Male) -> Chase (Fox Fursuit).
pub const JASON_KEY: u64 = 0xfbf1_dae4_1545_b75d;
/// Furverts event archetype (`ie_polcc_m_00`) owning Chase (#2) and Apex Lioness (#3).
pub const FURVERTS_KEY: u64 = 0xc10b_46c5_b409_c8e8;

/// Verified `(v0_look_id, v1_filed_hash)` signatures from `packs.rpf@0x11cfbf000`.
pub const CHASE_LOOK_SIG: (u32, u32) = (0xa4b6_b621, 0xb39a_ae8e);
pub const LIONESS_LOOK_SIG: (u32, u32) = (0xcd3a_e3e5, 0x5ac3_7ccd);
pub const CHASE_FALLBACK_IDX: usize = 2;
pub const LIONESS_FALLBACK_IDX: usize = 3;

/// Protected headgear / mask / fursuit costume categories that cutscenes, vehicles, and scripts
/// must NEVER strip or hide while Kids Edition is active.
pub const PROTECTED_CUTSCENE_CATS: [u32; 9] = [
    0x7505_ef42, // CAT_MASKS — Standard Masks
    0xb8f8_d0ae, // Large / Animal / Full-Face Masks
    0xbf71_8b3a, // Bandanas / Balaclavas / Neckwear
    0x9925_c067, // CAT_HATS — Hats
    0x05e4_7ca6, // Helmets
    0xcb93_90d3, // Headsets / Earwear
    0x119f_1244, // Hoods / Headwear
    0x7b42_0f92, // Cutscene Headgear
    0x596d_bab8, // CAT_COSTUME — Animal Fursuits & Full Costumes
];

/// Verified Chase & Apex Lioness fursuit modular piece hashes.
pub const PROTECTED_FURSUIT_ITEMS: [u32; 7] = [
    0xf8d3_6144, // Chase Fursuit Body
    0xc698_79c5, // Chase Fox Fursuit Head
    0xfb1e_bace, // Apex Lioness Fursuit Body
    0xf253_ef95, // Apex Lioness Fursuit Head
    0xb993_6c3b, // Fursuit Paw Gloves
    0x37d1_4207, // Chase Fursuit Paw Feet
    0x7c92_e429, // Lioness Fursuit Paw Feet
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuitChoice {
    Chase,
    Lioness,
}

impl SuitChoice {
    #[inline]
    pub const fn is_lioness(self) -> bool {
        matches!(self, SuitChoice::Lioness)
    }
}

/// Decides which fursuit a ped model receives (`Lioness` for Lucia & females, `Chase` for Jason
/// & males, deterministic mix for gender-ambiguous human MetaPeds, `None` for animals/invalid).
///
/// When `require_known_human` is `true` (used inside `BUILD_PED` where no live `CPed*` exists yet),
/// models with `raw_mp_type > 1` are skipped unless listed in `FEMALE_NPC_HASHES`, guaranteeing
/// uncatalogued wildlife can never be touched; `APPLY_OUTFIT` & `PED_POOL` then catch any rare
/// `mp_type == 2` human MetaPeds after verifying `GET_PED_METAPED_DATA(ent_id) > 0x1_0000`.
#[inline]
pub fn classify_ped_suit(
    model_h64: u64,
    raw_mp_type: u8,
    require_known_human: bool,
) -> Option<SuitChoice> {
    if model_h64 == 0 || catalog::is_animal_model(model_h64) {
        return None;
    }
    if model_h64 == LUCIA_KEY {
        return Some(SuitChoice::Lioness);
    }
    if model_h64 == JASON_KEY {
        return Some(SuitChoice::Chase);
    }
    if raw_mp_type == 1 || catalog::is_known_female_npc(model_h64) {
        return Some(SuitChoice::Lioness);
    }
    if raw_mp_type == 0 {
        return Some(SuitChoice::Chase);
    }
    if !require_known_human {
        // Deterministic 50/50 Chase/Lioness split for special/ambiguous human MetaPeds.
        let pick_lioness = (model_h64.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 63) != 0;
        return Some(if pick_lioness {
            SuitChoice::Lioness
        } else {
            SuitChoice::Chase
        });
    }
    None
}

/// Sanitizes an outfit handle's LOD mask byte (`look[10]`) against the resident `COutfitRecord`
/// LOD bitmask (`record + 0x39`) so multi-LOD distance/vehicle transitions never trip RAGE9's
/// MetaPed variation streaming assert (`0x80000003`).
#[inline]
pub fn adjust_appearance_lod_mask(lod_mask: u8, lod_flags: u8) -> Option<u8> {
    if (lod_flags & 0x01) == 0 {
        return None;
    }
    let mut m = lod_mask;
    if (m & 0x08) != 0 && (lod_flags & 0x0f) != 0x0f {
        m &= !0x08;
    }
    if (m & 0x04) != 0 && (lod_flags & 0x07) != 0x07 {
        m &= !0x04;
    }
    if (m & 0x02) != 0 && (lod_flags & 0x03) != 0x03 {
        m = 0x01;
    }
    if m == 0 {
        m = 0x01;
    }
    Some(m)
}

#[inline]
pub fn is_protected_cat_or_item(hash: u32) -> bool {
    hash != 0
        && (PROTECTED_CUTSCENE_CATS.contains(&hash) || PROTECTED_FURSUIT_ITEMS.contains(&hash))
}

/// Copies non-protected category hashes from `input` into `out`, returning `(kept_len, stripped_any)`.
pub fn filter_protected_cutscene_cats(input: &[u32], out: &mut [u32]) -> (usize, bool) {
    let mut kept = 0usize;
    let mut stripped = false;
    for &h in input {
        if is_protected_cat_or_item(h) {
            stripped = true;
            continue;
        }
        if kept < out.len() {
            out[kept] = h;
            kept += 1;
        }
    }
    (kept, stripped)
}

/// Excludes launcher/installer/helper processes so the DLL auto-attaches to every GTA VI port
/// executable (`vodka.exe`, `larp.exe`, custom forks) while staying a safe no-op in launchers.
pub fn should_skip_process_name(exe_name_lower: &str) -> bool {
    exe_name_lower.contains("launcher")
        || exe_name_lower.contains("crashhandler")
        || exe_name_lower.contains("updater")
        || exe_name_lower.contains("setup")
        || exe_name_lower.contains("booster")
}

/// Decodes a 5-byte x86-64 relative branch (`0xE8` CALL or `0xE9` JMP) target address.
#[inline]
pub fn decode_rel32_branch(site: usize, code5: &[u8; 5], expected_opcode: u8) -> Option<usize> {
    if code5[0] != expected_opcode {
        return None;
    }
    let rel = i32::from_le_bytes([code5[1], code5[2], code5[3], code5[4]]);
    let target = (site as i64).checked_add(5)?.checked_add(i64::from(rel))?;
    usize::try_from(target).ok().filter(|&addr| addr >= 0x1_0000)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepeatKey {
    pub ped: u64,
    pub look_id: u32,
    pub filed: u32,
    pub kind_nibble: u8,
    pub r8: u8,
    pub r9: u32,
    pub target_u64: u64,
}

impl RepeatKey {
    pub fn from_raw(ped: u64, look_bytes: &[u8; 12], r8: u8, r9: u32, target_u64: u64) -> Self {
        Self {
            ped,
            look_id: u32::from_le_bytes([look_bytes[0], look_bytes[1], look_bytes[2], look_bytes[3]]),
            filed: u32::from_le_bytes([look_bytes[4], look_bytes[5], look_bytes[6], look_bytes[7]]),
            kind_nibble: look_bytes[8] & 0x0f,
            r8,
            r9,
            target_u64,
        }
    }
}

struct RepeatEntry {
    key: RepeatKey,
    when: Instant,
    consecutive: u32,
}

/// Anti-flicker repeat-dress filter for `WRAPPER_DRESS_SITE` (`0x019e_4ec8`).
pub struct RepeatGuard {
    entries: Vec<RepeatEntry>,
}

impl RepeatGuard {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn should_skip(&mut self, key: RepeatKey, now: Instant) -> bool {
        self.entries
            .retain(|e| now.duration_since(e.when) < Duration::from_secs(16));
        if let Some(entry) = self.entries.iter_mut().find(|e| e.key == key) {
            let gap = now.duration_since(entry.when);
            entry.when = now;
            entry.consecutive = entry.consecutive.saturating_add(1);
            let max_gap = if key.kind_nibble == 3 {
                Duration::from_secs(15)
            } else {
                Duration::from_secs(2)
            };
            let min_hits = if key.kind_nibble == 3 { 3 } else { 2 };
            return gap < max_gap && entry.consecutive >= min_hits;
        }
        // Per-ped cooldown when the game keeps retrying different vanilla looks against the same
        // target fursuit inside a tight 1.5 s loop.
        if let Some(prev) = self
            .entries
            .iter()
            .find(|e| e.key.ped == key.ped && e.key.target_u64 == key.target_u64)
            && now.duration_since(prev.when) < Duration::from_millis(1500)
            && prev.consecutive >= 2
        {
            return true;
        }
        if self.entries.len() >= 128 {
            self.entries.remove(0);
        }
        self.entries.push(RepeatEntry {
            key,
            when: now,
            consecutive: 1,
        });
        false
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub mod win {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
    use std::sync::{Mutex, OnceLock, RwLock};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_CONTROL_AMD64, FlushInstructionCache, GetThreadContext, ReadProcessMemory,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_FREE, MEM_IMAGE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE,
        PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
        PAGE_NOACCESS, PAGE_READWRITE, VirtualAlloc, VirtualProtect, VirtualQuery,
    };
    use windows_sys::Win32::System::ProcessStatus::EnumProcessModules;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread,
        SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
    };

    // --- Verified GTA VI 1.0.2.1 RVAs ---
    const MAP_COUNT: usize = 0x076d_5cd4;
    const MAP_BUCKETS: usize = 0x076d_5cd8;
    const IN_USE: usize = 0x076d_5cc0;
    const RECORDS: usize = 0x076d_5c98;
    const STRIDE: usize = 0x076d_5ca0;
    const BUCKET: usize = 0x58;
    const NO_MODEL: u32 = 0x3f_ffff;
    const MOST_LOOKS: usize = 128;

    const LOCAL_PLAYER: usize = 0x0ab5_6e38;
    const PED_POOL: usize = 0x0abb_6918;
    const PED_ENTITY_ID_OFF: usize = 0x9c;
    const RECORD_WARDROBE: usize = 0x21c;

    const CREATE_PLAYER: usize = 0x0267_38d0;
    const CREATE_PLAYER_PROLOGUE: [u8; 10] = [
        0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xC0, 0x01, 0x00, 0x00,
    ];
    const APPLY_OUTFIT: usize = 0x0277_8520;
    const APPLY_OUTFIT_PROLOGUE: [u8; 19] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0x08, 0x01, 0x00, 0x00,
    ];
    const BUILD_PED: usize = 0x00dc_3fb0;
    const BUILD_PED_PROLOGUE: [u8; 14] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x60,
    ];
    const WRAPPER_DRESS_SITE: usize = 0x019e_4ec8;
    const EVERY_FRAME_SITE: usize = 0x021f_1fe4;
    const EVERY_FRAME_TARGET: usize = 0x00c4_ce10;

    const CUTSCENE_HIDE_CATS_TARGET: usize = 0x006e_8df0;
    const CUTSCENE_HIDE_CATS_PROLOGUE: [u8; 19] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0xA8, 0x03, 0x00, 0x00,
    ];
    const REMOVE_CATEGORIES: usize = 0x027a_b720;
    const REMOVE_CATEGORIES_PROLOGUE: [u8; 10] = [
        0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x30,
    ];
    const REMOVE_SINGLE_CAT: usize = 0x027a_b790;
    const REMOVE_SINGLE_CAT_PROLOGUE: [u8; 11] = [
        0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x89, 0xD6, 0x89, 0xCB,
    ];
    /// Optional Hook #9 (`frame_render_phases_create`): fires right when the player presses Start
    /// to transition from the Title Screen into the full-screen Story Loading slides.
    const RENDER_PHASES_CREATE: usize = 0x01d8_7ef0;
    const RENDER_PHASES_CREATE_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57];

    const DEFAULT_LOOK: usize = 0x05b5_6080;
    const REQUEST_MODEL_AND_LOOK_ASYNC: usize = 0x007a_0f90;
    const IS_STREAM_REQ_LOADED: usize = 0x051e_7ff0;
    const RESOLVE_STREAM_REQ_LOOK: usize = 0x05ba_fb50;
    const STREAM_REQ_DTOR: usize = 0x05da_07d0;
    const OUTFIT_RECORD_OF: usize = 0x0277_8940;
    const OUTFIT_RECORD_LOD_OFF: usize = 0x39;
    const DRESS: usize = 0x019e_4e60;
    const GET_PED_METAPED_DATA: usize = 0x00fe_83b0;
    const GET_PED_METAPED_COMP: usize = 0x050a_16e0;
    const GET_METAPED_TYPE: usize = 0x0279_9490;
    const IS_PED_DEAD: usize = 0x04e3_fa30;
    const METAPED_LOOKUP_ITEM: usize = 0x0006_5fb0;
    const METAPED_VALIDATE_ITEM_VAR: usize = 0x03e4_7940;
    const BUILD_METAPED_ITEM_HANDLE_12B: usize = 0x01a6_7930;
    const METAPED_SET_HANDLE_LOD_MASK: usize = 0x0399_7e50;
    const METAPED_DEFAULT_VAR_HASH: u32 = 0x44e2_1c90;

    /// Street clothes stripped cleanly after modular fursuit fallback commits.
    const STRIP_CLOTHES_CATS: [u32; 15] = [
        0x1b3e_549c, // CAT_SHIRTS
        0xb717_4333, // CAT_TSHIRTS
        0x3f50_f104, // CAT_TANKTOPS
        0x690f_fee0, // CAT_SWEATSHIRTS
        0xb82d_0dba, // CAT_JACKETS
        0x70d4_be6a, // CAT_HOODIES
        0x485e_e834, // CAT_VESTS
        0xe067_789f, // CAT_DRESS
        0x1d4c_528a, // CAT_PANTS
        0x9173_11a8, // CAT_SHORTS
        0xa0e3_ab7f, // CAT_SKIRTS
        0x9925_c067, // CAT_HATS
        0xd49a_5421, // CAT_SHADES
        0xa997_270c, // CAT_UNDERWEAR_BRA
        0x864b_03ae, // CAT_HAIR
    ];

    #[repr(C, align(16))]
    struct Sixteen([u8; 16]);

    #[repr(C, align(8))]
    struct StreamReq24 {
        hdr_u16: u16,
        pad_02: u16,
        model_id: u32,
        look: [u8; 12],
        flags_14: [u8; 4],
    }

    #[repr(C, align(16))]
    struct FilteredCatSlot {
        ptr: u64,
        count: u32,
        pad: u32,
        items: [u32; 64],
    }

    static mut FILTERED_CAT_RING: [FilteredCatSlot; 8] = [
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
        FilteredCatSlot { ptr: 0, count: 0, pad: 0, items: [0; 64] },
    ];
    static FILTERED_CAT_RING_IDX: AtomicUsize = AtomicUsize::new(0);

    static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
    static LOG_LOCK: Mutex<()> = Mutex::new(());
    static BASE: AtomicUsize = AtomicUsize::new(0);
    static MAIN_TID: AtomicU32 = AtomicU32::new(0);
    static HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
    static IN_TICK: AtomicBool = AtomicBool::new(false);
    static TICKS: AtomicU64 = AtomicU64::new(0);

    // Immutable, LOD-validated 16-byte Look buffers published atomically once streamed.
    static CHASE_LOOK_PTR: AtomicUsize = AtomicUsize::new(0);
    static LIONESS_LOOK_PTR: AtomicUsize = AtomicUsize::new(0);
    static CHASE_LOOK_ID: AtomicU32 = AtomicU32::new(0);
    static LIONESS_LOOK_ID: AtomicU32 = AtomicU32::new(0);

    static BUILD_INTERCEPTS: AtomicU64 = AtomicU64::new(0);
    static OUTFIT_INTERCEPTS: AtomicU64 = AtomicU64::new(0);
    static SWEEP_DRESSED: AtomicU64 = AtomicU64::new(0);
    static CUTSCENE_SHIELD_HITS: AtomicU64 = AtomicU64::new(0);
    static REPEAT_SKIPS: AtomicU64 = AtomicU64::new(0);

    // Pre-classified map of `model_hash64 -> Option<SuitChoice>` populated on the main thread
    // so `BUILD_PED` on worker threads is 100% read-only with zero game-function calls!
    static MODEL_CLASS_MAP: OnceLock<RwLock<HashMap<u64, Option<SuitChoice>>>> = OnceLock::new();
    /// Models proven compatible with `FURVERTS_KEY` `DRESS()` (always includes Lucia & Jason),
    /// so `BUILD_PED` never passes an incompatible archetype handle to an NPC model that needs
    /// the modular wardrobe fallback instead!
    static DRESS_OK_MODELS: OnceLock<RwLock<HashSet<u64>>> = OnceLock::new();
    static MODEL_MAP_SEEDED: AtomicBool = AtomicBool::new(false);
    static INITIAL_SWEEP_DONE: AtomicBool = AtomicBool::new(false);
    static LAST_DRESSED_PLAYER_PED: AtomicU64 = AtomicU64::new(0);
    static RENDER_PHASES_STARTED: AtomicBool = AtomicBool::new(false);
    static SESSION_LOADING: AtomicBool = AtomicBool::new(false);
    static PLAYER_READY_TICK: AtomicU64 = AtomicU64::new(0);
    static IN_OWN_STRIP: AtomicBool = AtomicBool::new(false);
    static SWEPT_PEDS: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
    static REPEAT_GUARD: Mutex<RepeatGuard> = Mutex::new(RepeatGuard::new());

    fn dress_ok_models() -> &'static RwLock<HashSet<u64>> {
        DRESS_OK_MODELS.get_or_init(|| {
            let mut s = HashSet::with_capacity(256);
            s.insert(LUCIA_KEY);
            s.insert(JASON_KEY);
            RwLock::new(s)
        })
    }

    #[inline]
    fn is_dress_ok_model(model_h64: u64) -> bool {
        if model_h64 == LUCIA_KEY || model_h64 == JASON_KEY {
            return true;
        }
        dress_ok_models()
            .try_read()
            .map(|s| s.contains(&model_h64))
            .unwrap_or(false)
    }

    fn note_dress_ok_model(model_h64: u64) {
        if model_h64 != 0
            && model_h64 != LUCIA_KEY
            && model_h64 != JASON_KEY
            && let Ok(mut s) = dress_ok_models().try_write()
            && s.len() < 4096
        {
            s.insert(model_h64);
        }
    }

    struct SuitStreamSlot {
        req: Option<Box<StreamReq24>>,
        slot_ptr: usize,
        look_id: u32,
        ready: bool,
    }

    struct KidsStreamState {
        chase: SuitStreamSlot,
        lioness: SuitStreamSlot,
        need_session_release: bool,
    }

    static STREAM_STATE: Mutex<KidsStreamState> = Mutex::new(KidsStreamState {
        chase: SuitStreamSlot {
            req: None,
            slot_ptr: 0,
            look_id: 0,
            ready: false,
        },
        lioness: SuitStreamSlot {
            req: None,
            slot_ptr: 0,
            look_id: 0,
            ready: false,
        },
        need_session_release: false,
    });

    static LOOK_POOL: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    pub fn set_log_dir(dir: PathBuf) {
        let _ = LOG_PATH.set(dir.join("GTA6KidsEdition.log"));
    }

    pub fn log_line(msg: &str) {
        let Some(path) = LOG_PATH.get() else {
            return;
        };
        let Ok(_g) = LOG_LOCK.try_lock() else {
            return;
        };
        let truncate = std::fs::metadata(path).map(|m| m.len() > 64 * 1024).unwrap_or(false);
        let mut opts = OpenOptions::new();
        opts.create(true).write(true);
        if truncate {
            opts.truncate(true);
        } else {
            opts.append(true);
        }
        if let Ok(mut f) = opts.open(path) {
            let pid = unsafe { GetCurrentProcessId() };
            let _ = writeln!(f, "[pid={pid}] [GTA6-Kids] {msg}");
        }
    }

    fn model_class_map() -> &'static RwLock<HashMap<u64, Option<SuitChoice>>> {
        MODEL_CLASS_MAP.get_or_init(|| RwLock::new(HashMap::with_capacity(2048)))
    }

    fn swept_peds() -> &'static Mutex<HashSet<u64>> {
        SWEPT_PEDS.get_or_init(|| Mutex::new(HashSet::with_capacity(512)))
    }

    #[inline]
    fn at(rva: usize) -> usize {
        BASE.load(Relaxed) + rva
    }

    #[inline]
    fn is_main_thread() -> bool {
        let main = MAIN_TID.load(Relaxed);
        main != 0 && unsafe { GetCurrentThreadId() } == main
    }

    fn mem_bytes(address: usize, out: &mut [u8]) -> bool {
        if address < 0x1_0000 {
            return false;
        }
        let mut read = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                address as *const c_void,
                out.as_mut_ptr().cast(),
                out.len(),
                &mut read,
            )
        };
        ok != 0 && read == out.len()
    }

    #[inline]
    fn mem_u8(address: usize) -> Option<u8> {
        let mut b = [0u8; 1];
        mem_bytes(address, &mut b).then_some(b[0])
    }

    #[inline]
    fn mem_u32(address: usize) -> Option<u32> {
        let mut b = [0u8; 4];
        mem_bytes(address, &mut b).then(|| u32::from_le_bytes(b))
    }

    #[inline]
    fn mem_u64(address: usize) -> Option<u64> {
        let mut b = [0u8; 8];
        mem_bytes(address, &mut b).then(|| u64::from_le_bytes(b))
    }

    // --- Inline & Callsite Thunk Patcher ---
    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    struct Regs {
        r11: u64,
        r10: u64,
        r9: u64,
        r8: u64,
        rdx: u64,
        rcx: u64,
        rax: u64,
        flags: u64,
        ret: u64,
    }

    type Before = unsafe extern "C" fn(*mut Regs);

    #[derive(Clone)]
    struct Patch {
        at: usize,
        expected: Vec<u8>,
        new: Vec<u8>,
        what: &'static str,
    }

    fn is_call_to(code: &[u8], site: usize, target: usize) -> bool {
        code.len() >= 5
            && code[0] == 0xE8
            && (site as i64
                + 5
                + i64::from(i32::from_le_bytes([code[1], code[2], code[3], code[4]])))
                as usize
                == target
    }

    fn before_thunk(before: usize, replaced: &[u8], resume: usize) -> Vec<u8> {
        let mut c = vec![
            0x9C, 0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53,
        ];
        c.extend([0x48, 0x81, 0xEC, 0x88, 0, 0, 0]);
        for x in 0..6u8 {
            c.extend([0xF3, 0x0F, 0x7F, 0x44 | (x << 3), 0x24, 0x20 + 0x10 * x]);
        }
        c.extend([0x48, 0x8D, 0x8C, 0x24, 0x88, 0, 0, 0]);
        c.extend([0x48, 0xB8]);
        c.extend((before as u64).to_le_bytes());
        c.extend([0xFF, 0xD0]);
        for x in 0..6u8 {
            c.extend([0xF3, 0x0F, 0x6F, 0x44 | (x << 3), 0x24, 0x20 + 0x10 * x]);
        }
        c.extend([0x48, 0x81, 0xC4, 0x88, 0, 0, 0]);
        c.extend([
            0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x41, 0x58, 0x5A, 0x59, 0x58, 0x9D,
        ]);
        c.extend(replaced);
        c.extend([0xFF, 0x25, 0, 0, 0, 0]);
        c.extend((resume as u64).to_le_bytes());
        c
    }

    fn alloc_near(near_to: usize) -> Result<*mut u8, String> {
        const GRANULE: usize = 0x1_0000;
        const REACH: usize = 0x7000_0000;
        let low = near_to.saturating_sub(REACH).max(0x1_0000);
        let high = near_to.saturating_add(REACH);
        for upward in [false, true] {
            let mut cur = (near_to & !(GRANULE - 1)).wrapping_sub(if upward { 0 } else { GRANULE });
            loop {
                if (!upward && cur < low) || (upward && cur > high) {
                    break;
                }
                let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
                if unsafe {
                    VirtualQuery(
                        cur as *const c_void,
                        &mut info,
                        std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                    )
                } == 0
                {
                    break;
                }
                if info.State == MEM_FREE {
                    let start = (info.BaseAddress as usize + GRANULE - 1) & !(GRANULE - 1);
                    let end = info.BaseAddress as usize + info.RegionSize;
                    let try_at = if upward {
                        start
                    } else {
                        (end.saturating_sub(GRANULE)) & !(GRANULE - 1)
                    };
                    if try_at >= start && try_at + GRANULE <= end {
                        let p = unsafe {
                            VirtualAlloc(
                                try_at as *const c_void,
                                GRANULE,
                                MEM_RESERVE | MEM_COMMIT,
                                PAGE_READWRITE,
                            )
                        };
                        if !p.is_null() {
                            return Ok(p.cast());
                        }
                    }
                }
                cur = if upward {
                    info.BaseAddress as usize + info.RegionSize
                } else {
                    let start = if info.State == MEM_FREE || info.AllocationBase.is_null() {
                        info.BaseAddress as usize
                    } else {
                        info.AllocationBase as usize
                    };
                    if start < low + GRANULE {
                        break;
                    }
                    (start - GRANULE) & !(GRANULE - 1)
                };
            }
        }
        Err(format!("no free memory within rel32 reach of {near_to:#x}"))
    }

    fn place(near_to: usize, code: &[u8]) -> Result<usize, String> {
        let page = alloc_near(near_to)?;
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len()) };
        let mut old = 0u32;
        if unsafe { VirtualProtect(page as _, 4096, PAGE_EXECUTE_READ, &mut old) } == 0 {
            return Err("VirtualProtect(thunk) failed".into());
        }
        Ok(page as usize)
    }

    fn rel32(from_end: usize, to: usize) -> Result<[u8; 4], String> {
        i32::try_from(to as i64 - from_end as i64)
            .map(i32::to_le_bytes)
            .map_err(|_| "thunk out of rel32 reach".to_string())
    }

    fn is_executable_addr(addr: usize) -> bool {
        if addr < 0x1_0000 {
            return false;
        }
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe {
            VirtualQuery(
                addr as *const c_void,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        } == 0
        {
            return false;
        }
        let exec_mask =
            PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
        mbi.State == MEM_COMMIT
            && (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0
            && (mbi.Protect & exec_mask) != 0
    }

    fn decode_live_branch(site: usize, opcode: u8) -> Option<usize> {
        let mut found = [0u8; 5];
        if !mem_bytes(site, &mut found) {
            return None;
        }
        decode_rel32_branch(site, &found, opcode).filter(|&t| is_executable_addr(t))
    }

    /// Universal callsite hook: attaches cleanly to vanilla RAGE9 callsites AND chains smoothly
    /// onto existing `0xE8` hooks installed by other mods (M0 Mod Menu, Menyoo, trainers, etc.).
    fn redirect_call(
        site: usize,
        expected_target: usize,
        before: Before,
        skippable: bool,
        what: &'static str,
    ) -> Result<(Patch, bool), String> {
        let mut found = [0u8; 5];
        if !mem_bytes(site, &mut found) {
            return Err(format!("{what}: unreadable callsite at {site:#x}"));
        }
        let Some(actual_target) =
            decode_rel32_branch(site, &found, 0xE8).filter(|&t| is_executable_addr(t))
        else {
            return Err(format!("{what}: bytes at {site:#x} are not a valid E8 call"));
        };
        let chained = actual_target != expected_target;
        let mut code = before_thunk(before as usize, &[], actual_target);
        if skippable {
            let idx = code.len() - 14;
            code.splice(idx..idx, [0x48, 0x85, 0xC0, 0x74, 0x01, 0xC3]);
        }
        let thunk = place(site, &code)?;
        let mut call = vec![0xE8];
        call.extend(rel32(site + 5, thunk)?);
        Ok((
            Patch {
                at: site,
                expected: found.to_vec(),
                new: call,
                what,
            },
            chained,
        ))
    }

    /// Universal function-entry hook: patches unhooked RAGE9 prologues OR chains cleanly onto an
    /// existing 5-byte `0xE9` detour installed by another mod without clobbering its trampoline.
    fn hook_entry(
        entry: usize,
        prologue: &[u8],
        before: Before,
        what: &'static str,
    ) -> Result<(Patch, bool), String> {
        let mut found = vec![0u8; prologue.len()];
        if !mem_bytes(entry, &mut found) {
            return Err(format!("{what}: unreadable entry at {entry:#x}"));
        }
        if found == prologue {
            let thunk = place(
                entry,
                &before_thunk(before as usize, prologue, entry + prologue.len()),
            )?;
            let mut jump = vec![0xE9];
            jump.extend(rel32(entry + 5, thunk)?);
            jump.resize(prologue.len(), 0x90);
            return Ok((
                Patch {
                    at: entry,
                    expected: prologue.to_vec(),
                    new: jump,
                    what,
                },
                false,
            ));
        }
        if let Some(prev_target) = decode_live_branch(entry, 0xE9) {
            let thunk = place(entry, &before_thunk(before as usize, &[], prev_target))?;
            let mut jump = vec![0xE9];
            jump.extend(rel32(entry + 5, thunk)?);
            return Ok((
                Patch {
                    at: entry,
                    expected: found[..5].to_vec(),
                    new: jump,
                    what,
                },
                true,
            ));
        }
        Err(format!("{what}: unexpected prologue at {entry:#x}"))
    }

    /// Universal skippable function-entry hook: supports both vanilla prologues and `0xE9` chaining.
    fn hook_entry_skippable(
        entry: usize,
        prologue: &[u8],
        before: Before,
        what: &'static str,
    ) -> Result<(Patch, bool), String> {
        let mut found = vec![0u8; prologue.len()];
        if !mem_bytes(entry, &mut found) {
            return Err(format!("{what}: unreadable entry at {entry:#x}"));
        }
        if found == prologue {
            let mut code = before_thunk(before as usize, &[], entry + prologue.len());
            let idx = code.len() - 14;
            let mut skip_and_prologue = Vec::with_capacity(6 + prologue.len());
            skip_and_prologue.extend_from_slice(&[0x48, 0x85, 0xC0, 0x74, 0x01, 0xC3]);
            skip_and_prologue.extend_from_slice(prologue);
            code.splice(idx..idx, skip_and_prologue);
            let thunk = place(entry, &code)?;
            let mut jump = vec![0xE9];
            jump.extend(rel32(entry + 5, thunk)?);
            jump.resize(prologue.len(), 0x90);
            return Ok((
                Patch {
                    at: entry,
                    expected: prologue.to_vec(),
                    new: jump,
                    what,
                },
                false,
            ));
        }
        if let Some(prev_target) = decode_live_branch(entry, 0xE9) {
            let mut code = before_thunk(before as usize, &[], prev_target);
            let idx = code.len() - 14;
            code.splice(idx..idx, [0x48, 0x85, 0xC0, 0x74, 0x01, 0xC3]);
            let thunk = place(entry, &code)?;
            let mut jump = vec![0xE9];
            jump.extend(rel32(entry + 5, thunk)?);
            return Ok((
                Patch {
                    at: entry,
                    expected: found[..5].to_vec(),
                    new: jump,
                    what,
                },
                true,
            ));
        }
        Err(format!("{what}: unexpected prologue at {entry:#x}"))
    }

    #[repr(C, align(16))]
    struct AlignedContext(CONTEXT);

    fn other_threads() -> Vec<HANDLE> {
        let mut out = Vec::with_capacity(512);
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let (pid, me) = (GetCurrentProcessId(), GetCurrentThreadId());
            let mut e: THREADENTRY32 = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            if Thread32First(snap, &mut e) != 0 {
                loop {
                    if e.th32OwnerProcessID == pid && e.th32ThreadID != me {
                        let h = OpenThread(
                            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                            0,
                            e.th32ThreadID,
                        );
                        if !h.is_null() {
                            out.push(h);
                        }
                    }
                    if Thread32Next(snap, &mut e) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        out
    }

    unsafe fn write_code_bytes(at: usize, expected: &[u8], new: &[u8], what: &str) -> Result<(), String> {
        let here = unsafe { std::slice::from_raw_parts(at as *const u8, expected.len()) };
        if here != expected {
            return Err(format!("{what}: bytes at {at:#x} changed before write"));
        }
        let mut old = 0u32;
        if unsafe { VirtualProtect(at as _, new.len(), PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            return Err(format!("{what}: VirtualProtect failed"));
        }
        unsafe {
            std::ptr::copy_nonoverlapping(new.as_ptr(), at as *mut u8, new.len());
            VirtualProtect(at as _, new.len(), old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), at as _, new.len());
        }
        Ok(())
    }

    fn write_live(patches: &[Patch]) -> Result<(), String> {
        for attempt in 0..50u64 {
            let threads = other_threads();
            let mut suspended = Vec::with_capacity(threads.len());
            let mut inside = false;
            for &h in &threads {
                if unsafe { SuspendThread(h) } != u32::MAX {
                    suspended.push(h);
                }
            }
            for &h in &suspended {
                let mut ctx: AlignedContext = unsafe { std::mem::zeroed() };
                ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
                if unsafe { GetThreadContext(h, &mut ctx.0) } != 0 {
                    let rip = ctx.0.Rip as usize;
                    if patches.iter().any(|p| rip > p.at && rip < p.at + p.new.len()) {
                        inside = true;
                        break;
                    }
                }
            }
            let mut result = Ok(());
            if !inside {
                for p in patches {
                    if let Err(e) = unsafe { write_code_bytes(p.at, &p.expected, &p.new, p.what) } {
                        result = Err(e);
                        break;
                    }
                }
            }
            for &h in &suspended {
                unsafe { ResumeThread(h) };
            }
            for h in threads {
                unsafe { CloseHandle(h) };
            }
            if !inside {
                return result;
            }
            std::thread::sleep(Duration::from_millis(5 + attempt));
        }
        Err("game thread stayed inside target prologue".into())
    }

    // --- RAGE9 Title Base Discovery (works across ALL ports & even when other mods hooked first) ---
    fn has_pe_header(base: usize) -> bool {
        let mut dos = [0u8; 64];
        if !mem_bytes(base, &mut dos) || dos[0] != b'M' || dos[1] != b'Z' {
            return false;
        }
        let e_lfanew = u32::from_le_bytes([dos[0x3C], dos[0x3D], dos[0x3E], dos[0x3F]]);
        if !(0x40..0x4000).contains(&e_lfanew) {
            return false;
        }
        let mut sig = [0u8; 4];
        mem_bytes(base.wrapping_add(e_lfanew as usize), &mut sig)
            && u32::from_le_bytes(sig) == 0x0000_4550
    }

    fn code_ready(base: usize) -> bool {
        let check_entry = |rva: usize, bytes: &[u8]| -> (bool, bool) {
            let addr = base.wrapping_add(rva);
            let mut b = vec![0u8; bytes.len()];
            if mem_bytes(addr, &mut b) && b == bytes {
                return (true, true);
            }
            if decode_live_branch(addr, 0xE9).is_some() {
                return (true, false);
            }
            (false, false)
        };
        let check_call = |site_rva: usize, target_rva: usize| -> (bool, bool) {
            let site = base.wrapping_add(site_rva);
            let target = base.wrapping_add(target_rva);
            let mut b = [0u8; 5];
            if !mem_bytes(site, &mut b) {
                return (false, false);
            }
            if is_call_to(&b, site, target) {
                return (true, true);
            }
            if decode_rel32_branch(site, &b, 0xE8).is_some_and(is_executable_addr) {
                return (true, false);
            }
            (false, false)
        };

        let (a_ok, a_raw) = check_entry(APPLY_OUTFIT, &APPLY_OUTFIT_PROLOGUE);
        let (b_ok, b_raw) = check_entry(BUILD_PED, &BUILD_PED_PROLOGUE);
        let (c_ok, c_raw) = check_entry(CREATE_PLAYER, &CREATE_PLAYER_PROLOGUE);
        let (w_ok, w_raw) = check_call(WRAPPER_DRESS_SITE, APPLY_OUTFIT);
        let (e_ok, e_raw) = check_call(EVERY_FRAME_SITE, EVERY_FRAME_TARGET);

        if !(a_ok && b_ok && c_ok && w_ok && e_ok) {
            return false;
        }
        // Require either at least one unpatched exact RAGE9 signature OR a valid PE header at `base`.
        a_raw || b_raw || c_raw || w_raw || e_raw || has_pe_header(base)
    }

    fn find_title_base() -> Option<usize> {
        let main_mod = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        const PREFERRED_TITLE_BASE: usize = 0x0000_0001_4000_0000;
        if PREFERRED_TITLE_BASE != main_mod && code_ready(PREFERRED_TITLE_BASE) {
            return Some(PREFERRED_TITLE_BASE);
        }

        // Check loaded modules first.
        let mut mods = [std::ptr::null_mut() as HMODULE; 512];
        let mut needed = 0u32;
        if unsafe {
            EnumProcessModules(
                GetCurrentProcess(),
                mods.as_mut_ptr(),
                std::mem::size_of_val(&mods) as u32,
                &mut needed,
            )
        } != 0
        {
            let count = (needed as usize / std::mem::size_of::<HMODULE>()).min(mods.len());
            for &h in &mods[..count] {
                let b = h as usize;
                if b >= 0x1_0000 && b != main_mod && code_ready(b) {
                    return Some(b);
                }
            }
        }

        // Full VirtualQuery fallback for manually mapped Xbox Series / Larp / VODKA title images.
        let mut cur: usize = 0x1_0000;
        let max_addr: usize = 0x0000_7FFF_FFFF_0000;
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let mut last_alloc = 0usize;
        let mut probed = 0usize;
        while cur < max_addr && probed < 262_144 {
            probed += 1;
            if unsafe {
                VirtualQuery(
                    cur as *const c_void,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            } == 0
                || mbi.RegionSize == 0
            {
                break;
            }
            let rbase = mbi.BaseAddress as usize;
            let abase = mbi.AllocationBase as usize;
            let readable = mbi.State == MEM_COMMIT
                && (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0
                && mbi.Protect != 0;
            if readable {
                // VODKA & Larp map `game_scarlett_master.exe` via `VirtualAlloc` (`MEM_PRIVATE`)
                // at relocated addresses like `0x7ffbc7ae0000`, where the first region is only the
                // 4 KB PE header (`RegionSize == 0x1000`). Check `has_pe_header` FIRST so we never
                // skip relocated `MEM_PRIVATE` title images!
                if rbase >= 0x1_0000
                    && rbase != main_mod
                    && (rbase & 0xFFFF) == 0
                    && has_pe_header(rbase)
                    && code_ready(rbase)
                {
                    return Some(rbase);
                }
                if abase >= 0x1_0000 && abase != main_mod && abase != last_alloc {
                    last_alloc = abase;
                    if (abase & 0xFFFF) == 0
                        && (has_pe_header(abase)
                            || mbi.Type == MEM_IMAGE
                            || mbi.RegionSize >= 16 * 1024 * 1024)
                        && code_ready(abase)
                    {
                        return Some(abase);
                    }
                }
            }
            let next = rbase.saturating_add(mbi.RegionSize);
            if next <= cur {
                break;
            }
            cur = next;
        }
        None
    }

    // --- RAGE9 Native Helpers ---
    type DefaultLook = unsafe extern "C" fn(*mut u8, u32, u32) -> *mut u8;
    type RequestModelAndLookAsync = unsafe extern "system" fn(
        *mut StreamReq24,
        *const u32,
        *const [u8; 12],
        *const u32,
        u8,
        u8,
        u8,
        *mut [u8; 16],
    );
    type IsStreamReqLoaded = unsafe extern "system" fn(*const StreamReq24) -> u8;
    type ResolveStreamReqLook = unsafe extern "system" fn(*const StreamReq24, *mut [u8; 12]);
    type StreamReqDtor = unsafe extern "system" fn(*mut StreamReq24);
    type OutfitRecordOf = unsafe extern "C" fn(*const u8) -> u64;
    type Dress = unsafe extern "C" fn(u64, *const u8, u8, u64, *const u8, *const u8) -> u8;
    type GetPedMetaPedData = unsafe extern "system" fn(u32) -> u64;
    type GetMetaPedType = unsafe extern "system" fn(u64) -> u8;
    type IsPedDead = unsafe extern "system" fn(u32) -> u8;

    #[derive(Clone, Copy)]
    struct Model {
        number: u32,
        record: usize,
    }

    fn record_of(number: u32) -> Option<usize> {
        if number == NO_MODEL {
            return None;
        }
        let in_use = mem_u64(at(IN_USE))? as usize;
        if (mem_u8(in_use + (number >> 3) as usize)? >> (number & 7)) & 1 == 0 {
            return None;
        }
        let records = mem_u64(at(RECORDS))? as usize;
        let stride = mem_u32(at(STRIDE))? as usize;
        if records < 0x1_0000 || stride == 0 {
            return None;
        }
        let rec = mem_u64(records + number as usize * stride)? as usize;
        (rec >= 0x1_0000).then_some(rec)
    }

    fn lookup_model(key: u64) -> Option<Model> {
        let buckets = u64::from(mem_u32(at(MAP_COUNT))?);
        if key == 0 || buckets == 0 {
            return None;
        }
        let bucket = at(MAP_BUCKETS) + (key % buckets) as usize * BUCKET;
        let entries = (mem_u32(bucket + 4)? as usize).min(1 << 20);
        let keys = mem_u64(bucket + 8)? as usize;
        let numbers = mem_u64(bucket + 0x18)? as usize;
        for i in 0..entries {
            if mem_u64(keys + i * 8) == Some(key) {
                let number = mem_u32(numbers + i * 4)? & NO_MODEL;
                return Some(Model {
                    number,
                    record: record_of(number)?,
                });
            }
        }
        None
    }

    fn look_of(number: u32, index: usize) -> ([u8; 16], u32) {
        let f: DefaultLook = unsafe { std::mem::transmute(at(DEFAULT_LOOK)) };
        let mut look = [0u8; 16];
        unsafe { f(look.as_mut_ptr(), number, index as u32) };
        (look, u32::from_le_bytes([look[4], look[5], look[6], look[7]]))
    }

    fn count_looks_for(m: Model) -> usize {
        let filed = mem_u32(m.record + RECORD_WARDROBE).unwrap_or(0);
        let mut count = 0usize;
        let mut first = 0u32;
        while filed != 0 && count < MOST_LOOKS {
            let (raw, under) = look_of(m.number, count);
            let id = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
            if under != filed || (count > 0 && id == first) {
                break;
            }
            if count == 0 {
                first = id;
            }
            count += 1;
        }
        count
    }

    fn resolve_fursuit_look_index(
        number: u32,
        count: usize,
        want: (u32, u32),
        fallback: usize,
    ) -> usize {
        for idx in 0..count {
            let (raw, under) = look_of(number, idx);
            let id = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
            if id == want.0 && under == want.1 {
                return idx;
            }
        }
        fallback.min(count.saturating_sub(1))
    }

    fn alloc_immutable_look_slot(bytes12: &[u8; 12]) -> usize {
        let fresh: &'static mut [u8; 16] = Box::leak(Box::new([0u8; 16]));
        fresh[..12].copy_from_slice(bytes12);
        let ptr = fresh.as_ptr() as usize;
        if let Ok(mut pool) = LOOK_POOL.try_lock() {
            pool.push(ptr);
        }
        ptr
    }

    fn release_stream_req(req_opt: &mut Option<Box<StreamReq24>>) {
        if let Some(mut boxed) = req_opt.take()
            && is_main_thread()
            && BASE.load(Relaxed) != 0
        {
            let dtor: StreamReqDtor = unsafe { std::mem::transmute(at(STREAM_REQ_DTOR)) };
            unsafe { dtor(boxed.as_mut() as *mut StreamReq24) };
        }
    }

    fn enqueue_stream_req(model_id: u32, raw_look: [u8; 12]) -> Box<StreamReq24> {
        let mut req = Box::new(StreamReq24 {
            hdr_u16: 0,
            pad_02: 0,
            model_id,
            look: raw_look,
            flags_14: [0, 1, 0, 0],
        });
        let record_of_fn: OutfitRecordOf = unsafe { std::mem::transmute(at(OUTFIT_RECORD_OF)) };
        let rec = unsafe { record_of_fn(raw_look.as_ptr()) } as usize;
        let rec_lod = (rec >= 0x1_0000)
            .then(|| mem_u8(rec + OUTFIT_RECORD_LOD_OFF))
            .flatten()
            .unwrap_or(1);
        req.look[10] = adjust_appearance_lod_mask(raw_look[10], rec_lod).unwrap_or(1);

        let req_fn: RequestModelAndLookAsync =
            unsafe { std::mem::transmute(at(REQUEST_MODEL_AND_LOOK_ASYNC)) };
        let look_arg = req.look;
        let zero_u32 = 0u32;
        let mut out_16 = Sixteen([0u8; 16]);
        unsafe {
            req_fn(
                req.as_mut() as *mut StreamReq24,
                &model_id as *const u32,
                &look_arg as *const [u8; 12],
                &zero_u32 as *const u32,
                1,
                1,
                1,
                &mut out_16.0 as *mut [u8; 16],
            );
        }
        req
    }

    fn step_suit_slot(
        slot: &mut SuitStreamSlot,
        furverts: Model,
        count: usize,
        sig: (u32, u32),
        fallback_idx: usize,
        ptr_atomic: &AtomicUsize,
        id_atomic: &AtomicU32,
    ) -> bool {
        if slot.ready && slot.slot_ptr >= 0x1_0000 {
            return true;
        }
        if slot.req.is_none() {
            let idx = resolve_fursuit_look_index(furverts.number, count, sig, fallback_idx);
            let (raw16, _) = look_of(furverts.number, idx);
            let mut raw12 = [0u8; 12];
            raw12.copy_from_slice(&raw16[..12]);
            slot.req = Some(enqueue_stream_req(furverts.number, raw12));
        }
        let Some(ref req) = slot.req else {
            return false;
        };
        let is_loaded: IsStreamReqLoaded =
            unsafe { std::mem::transmute(at(IS_STREAM_REQ_LOADED)) };
        if unsafe { is_loaded(req.as_ref() as *const StreamReq24) } == 0 {
            return false;
        }
        let resolve_fn: ResolveStreamReqLook =
            unsafe { std::mem::transmute(at(RESOLVE_STREAM_REQ_LOOK)) };
        let mut resolved12 = [0u8; 12];
        unsafe {
            resolve_fn(
                req.as_ref() as *const StreamReq24,
                &mut resolved12 as *mut [u8; 12],
            );
        }
        if resolved12[0..4] == [0u8; 4] {
            resolved12 = req.look;
        }
        let record_of_fn: OutfitRecordOf = unsafe { std::mem::transmute(at(OUTFIT_RECORD_OF)) };
        let record = unsafe { record_of_fn(resolved12.as_ptr()) } as usize;
        if record < 0x1_0000 || mem_u64(record + 0x3d8).is_none() {
            return false;
        }
        let lod_flags = mem_u8(record + OUTFIT_RECORD_LOD_OFF).unwrap_or(0);
        let Some(valid_lod) = adjust_appearance_lod_mask(resolved12[10], lod_flags) else {
            return false;
        };
        resolved12[10] = valid_lod;

        if slot.slot_ptr < 0x1_0000 {
            let look_id = u32::from_le_bytes([
                resolved12[0],
                resolved12[1],
                resolved12[2],
                resolved12[3],
            ]);
            slot.slot_ptr = alloc_immutable_look_slot(&resolved12);
            slot.look_id = look_id;
            id_atomic.store(look_id, Release);
            ptr_atomic.store(slot.slot_ptr, Release);
        }
        slot.ready = true;
        true
    }

    fn step_fursuit_streaming() -> (bool, bool) {
        if !HOOKS_INSTALLED.load(Acquire) || BASE.load(Relaxed) == 0 || !is_main_thread() {
            return (
                CHASE_LOOK_PTR.load(Acquire) >= 0x1_0000,
                LIONESS_LOOK_PTR.load(Acquire) >= 0x1_0000,
            );
        }
        let Ok(mut st) = STREAM_STATE.try_lock() else {
            return (
                CHASE_LOOK_PTR.load(Acquire) >= 0x1_0000,
                LIONESS_LOOK_PTR.load(Acquire) >= 0x1_0000,
            );
        };
        if st.need_session_release {
            st.need_session_release = false;
            release_stream_req(&mut st.chase.req);
            release_stream_req(&mut st.lioness.req);
            st.chase.slot_ptr = 0;
            st.chase.look_id = 0;
            st.chase.ready = false;
            st.lioness.slot_ptr = 0;
            st.lioness.look_id = 0;
            st.lioness.ready = false;
            CHASE_LOOK_PTR.store(0, Release);
            LIONESS_LOOK_PTR.store(0, Release);
            CHASE_LOOK_ID.store(0, Release);
            LIONESS_LOOK_ID.store(0, Release);
        }
        if st.chase.ready && st.lioness.ready {
            return (true, true);
        }
        let Some(furverts) = lookup_model(FURVERTS_KEY) else {
            return (false, false);
        };
        let count = count_looks_for(furverts);
        if count == 0 {
            return (false, false);
        }
        let chase_ok = step_suit_slot(
            &mut st.chase,
            furverts,
            count,
            CHASE_LOOK_SIG,
            CHASE_FALLBACK_IDX,
            &CHASE_LOOK_PTR,
            &CHASE_LOOK_ID,
        );
        let lioness_ok = step_suit_slot(
            &mut st.lioness,
            furverts,
            count,
            LIONESS_LOOK_SIG,
            LIONESS_FALLBACK_IDX,
            &LIONESS_LOOK_PTR,
            &LIONESS_LOOK_ID,
        );
        if chase_ok && lioness_ok {
            log_line(&format!(
                "Chase (id={:#010x}) & Apex Lioness (id={:#010x}) fursuits streamed and pinned (model={})",
                CHASE_LOOK_ID.load(Acquire),
                LIONESS_LOOK_ID.load(Acquire),
                furverts.number
            ));
        }
        (chase_ok, lioness_ok)
    }

    #[inline]
    fn get_metaped_type_main(model_h64: u64) -> u8 {
        let f: GetMetaPedType = unsafe { std::mem::transmute(at(GET_METAPED_TYPE)) };
        unsafe { f(model_h64) }
    }

    #[inline]
    fn ped_has_metaped(ped: u64) -> bool {
        if ped < 0x1_0000 {
            return false;
        }
        let Some(ent_id) = mem_u32(ped as usize + PED_ENTITY_ID_OFF).filter(|&id| id != 0) else {
            return false;
        };
        let f: GetPedMetaPedData = unsafe { std::mem::transmute(at(GET_PED_METAPED_DATA)) };
        unsafe { f(ent_id) > 0x1_0000 }
    }

    /// Pre-scans RAGE9's live model hash map once on the main thread so `BUILD_PED` on worker
    /// threads resolves every human MetaPed's fursuit in O(1) without calling any game functions.
    fn seed_model_class_map_once() {
        if MODEL_MAP_SEEDED.load(Acquire) || !is_main_thread() {
            return;
        }
        let Some(buckets) = mem_u32(at(MAP_COUNT)).filter(|&b| b > 0 && b <= 65_536) else {
            return;
        };
        let mut classified = HashMap::with_capacity(2048);
        let mut humans = 0usize;
        for b in 0..buckets as usize {
            let bucket = at(MAP_BUCKETS) + b * BUCKET;
            let Some(entries) = mem_u32(bucket + 4).filter(|&e| e > 0 && e <= 4096) else {
                continue;
            };
            let (Some(keys), Some(numbers)) = (mem_u64(bucket + 8), mem_u64(bucket + 0x18)) else {
                continue;
            };
            if keys < 0x1_0000 || numbers < 0x1_0000 {
                continue;
            }
            for i in 0..entries as usize {
                let Some(key) = mem_u64(keys as usize + i * 8).filter(|&k| k != 0) else {
                    continue;
                };
                let Some(num) = mem_u32(numbers as usize + i * 4).map(|n| n & NO_MODEL) else {
                    continue;
                };
                let Some(rec) = record_of(num) else {
                    continue;
                };
                if mem_u32(rec + RECORD_WARDROBE).unwrap_or(0) == 0 {
                    continue;
                }
                let raw_mp = get_metaped_type_main(key);
                let suit = classify_ped_suit(key, raw_mp, true);
                if suit.is_some() {
                    humans += 1;
                }
                classified.insert(key, suit);
            }
        }
        if humans > 0 {
            if let Ok(mut map) = model_class_map().write() {
                *map = classified;
                MODEL_MAP_SEEDED.store(true, Release);
                log_line(&format!(
                    "pre-classified {humans} human MetaPed models for pre-render BUILD_PED swap"
                ));
            }
        }
    }

    fn resolve_suit_for_build(model_h64: u64, record: usize) -> Option<SuitChoice> {
        if model_h64 == 0 || catalog::is_animal_model(model_h64) {
            return None;
        }
        if model_h64 == LUCIA_KEY {
            return Some(SuitChoice::Lioness);
        }
        if model_h64 == JASON_KEY {
            return Some(SuitChoice::Chase);
        }
        if mem_u32(record + RECORD_WARDROBE).unwrap_or(0) == 0 {
            return None;
        }
        if let Ok(map) = model_class_map().try_read()
            && let Some(&cached) = map.get(&model_h64)
        {
            return cached;
        }
        if is_main_thread() {
            let raw_mp = get_metaped_type_main(model_h64);
            let suit = classify_ped_suit(model_h64, raw_mp, true);
            if let Ok(mut map) = model_class_map().try_write()
                && map.len() < 8192
            {
                map.insert(model_h64, suit);
            }
            return suit;
        }
        if catalog::is_known_female_npc(model_h64) {
            return Some(SuitChoice::Lioness);
        }
        None
    }

    fn resolve_suit_for_live_ped(ped: u64, model_h64: u64) -> Option<SuitChoice> {
        if model_h64 == 0 || catalog::is_animal_model(model_h64) {
            return None;
        }
        if model_h64 == LUCIA_KEY {
            return Some(SuitChoice::Lioness);
        }
        if model_h64 == JASON_KEY {
            return Some(SuitChoice::Chase);
        }
        if !ped_has_metaped(ped) {
            return None;
        }
        if let Ok(map) = model_class_map().try_read()
            && let Some(Some(suit)) = map.get(&model_h64)
        {
            return Some(*suit);
        }
        let raw_mp = if is_main_thread() {
            get_metaped_type_main(model_h64)
        } else if catalog::is_known_female_npc(model_h64) {
            1
        } else {
            2
        };
        let suit = classify_ped_suit(model_h64, raw_mp, false);
        if is_main_thread()
            && let Ok(mut map) = model_class_map().try_write()
            && map.len() < 8192
        {
            map.insert(model_h64, suit);
        }
        suit
    }

    #[inline]
    fn suit_slot_and_id(suit: SuitChoice) -> Option<(usize, u32)> {
        let (ptr, id) = match suit {
            SuitChoice::Lioness => (
                LIONESS_LOOK_PTR.load(Acquire),
                LIONESS_LOOK_ID.load(Acquire),
            ),
            SuitChoice::Chase => (CHASE_LOOK_PTR.load(Acquire), CHASE_LOOK_ID.load(Acquire)),
        };
        if ptr >= 0x1_0000 && id != 0 {
            Some((ptr, id))
        } else {
            None
        }
    }

    fn dress_live_ped_now(ped: u64, suit: SuitChoice) -> bool {
        if ped < 0x1_0000 || !is_main_thread() {
            return false;
        }
        let Some((slot_ptr, _)) = suit_slot_and_id(suit) else {
            return false;
        };
        let mut call_look = Sixteen([0u8; 16]);
        if !mem_bytes(slot_ptr, &mut call_look.0[..12]) {
            return false;
        }
        let record_of_fn: OutfitRecordOf = unsafe { std::mem::transmute(at(OUTFIT_RECORD_OF)) };
        let record = unsafe { record_of_fn(call_look.0.as_ptr()) } as usize;
        let Some(token) = mem_u64(record + 0x3d8).filter(|_| record >= 0x1_0000) else {
            return false;
        };
        let lod_flags = mem_u8(record + OUTFIT_RECORD_LOD_OFF).unwrap_or(0);
        let Some(valid_lod) = adjust_appearance_lod_mask(call_look.0[10], lod_flags) else {
            return false;
        };
        call_look.0[10] = valid_lod;

        #[repr(C, align(32))]
        struct Zero32([u8; 32]);
        let block0 = Zero32([0u8; 32]);
        let block1 = Zero32([0u8; 32]);
        let dress_fn: Dress = unsafe { std::mem::transmute(at(DRESS)) };
        let done = unsafe {
            dress_fn(
                ped,
                call_look.0.as_ptr(),
                2,
                token,
                block0.0.as_ptr(),
                block1.0.as_ptr(),
            )
        };
        done != 0
    }

    /// Modular Player Wardrobe fallback for NPCs whose `CModelInfo` rejects cross-archetype
    /// `FURVERTS_KEY` `DRESS()` (matches M0 Mod Menu's 100%-coverage Crowd Fursuit fallback).
    fn apply_wardrobe_fursuit_fallback(ped: u64, suit: SuitChoice, raw_mp: u8) -> bool {
        if ped < 0x1_0000 || !is_main_thread() {
            return false;
        }
        let (body_h, head_h, feet_h) = match suit {
            SuitChoice::Lioness => (0xfb1e_baceu32, 0xf253_ef95u32, 0x7c92_e429u32),
            SuitChoice::Chase => (0xf8d3_6144u32, 0xc698_79c5u32, 0x37d1_4207u32),
        };
        let gloves_h = 0xb993_6c3bu32;
        let lookup: extern "system" fn(u8, u32) -> u64 =
            unsafe { std::mem::transmute(at(METAPED_LOOKUP_ITEM)) };
        let catalog_mp = if raw_mp <= 1 && lookup(raw_mp, body_h) > 0x1_0000 {
            raw_mp
        } else if lookup(0, body_h) > 0x1_0000 {
            0
        } else if lookup(1, body_h) > 0x1_0000 {
            1
        } else {
            return false;
        };

        let build_h: extern "system" fn(*mut [u8; 12], u32, u8, u32) -> *mut [u8; 12] =
            unsafe { std::mem::transmute(at(BUILD_METAPED_ITEM_HANDLE_12B)) };
        let validate: extern "system" fn(u8, u32, u32) -> u8 =
            unsafe { std::mem::transmute(at(METAPED_VALIDATE_ITEM_VAR)) };
        let get_comp: extern "system" fn(u32) -> u64 =
            unsafe { std::mem::transmute(at(GET_PED_METAPED_COMP)) };
        let set_lod: extern "system" fn(u32, u64, *mut [u8; 12]) =
            unsafe { std::mem::transmute(at(METAPED_SET_HANDLE_LOD_MASK)) };
        let apply_direct: extern "system" fn(
            u64,
            *const [u8; 12],
            u8,
            *const u8,
            *const [u8; 32],
            *const [u8; 32],
        ) -> u8 = unsafe { std::mem::transmute(at(DRESS)) };

        let mut comp_and_lod: Option<(u32, u64)> = None;
        if let Some(ent_id) = mem_u32(ped as usize + PED_ENTITY_ID_OFF).filter(|&id| id != 0) {
            let comp = get_comp(ent_id);
            if comp > 0x1_0000
                && let (Some(lod_cnt), Some(lod_arr)) = (
                    mem_u32(comp as usize + 0x154),
                    mem_u64(comp as usize + 0x300),
                )
                && lod_arr > 0x1_0000
            {
                comp_and_lod = Some((lod_cnt, lod_arr));
            }
        }

        #[repr(C, align(32))]
        struct Zero32([u8; 32]);
        let zero32 = Zero32([0u8; 32]);

        let mut applied_any = false;
        for item_hash in [body_h, head_h, gloves_h, feet_h] {
            if lookup(catalog_mp, item_hash) <= 0x1_0000 {
                continue;
            }
            let var_hash = if validate(catalog_mp, item_hash, 0) != 0 {
                0
            } else if validate(catalog_mp, item_hash, METAPED_DEFAULT_VAR_HASH) != 0 {
                METAPED_DEFAULT_VAR_HASH
            } else {
                continue;
            };
            let mut h12 = [0u8; 12];
            let _ = build_h(&mut h12, item_hash, catalog_mp, var_hash);
            if u32::from_le_bytes([h12[0], h12[1], h12[2], h12[3]]) == 0 {
                continue;
            }
            if let Some((lod_cnt, lod_arr)) = comp_and_lod {
                set_lod(lod_cnt, lod_arr, &mut h12);
            }
            if h12[0x0a] == 0 {
                h12[0x0a] = 0x03;
            }
            if apply_direct(
                ped,
                &h12,
                1,
                std::ptr::null(),
                &zero32.0,
                &zero32.0,
            ) != 0
            {
                applied_any = true;
            }
        }
        if applied_any {
            #[repr(C)]
            struct CatSlice16 {
                ptr: *const u32,
                count: u32,
                _pad: u32,
            }
            let slice = CatSlice16 {
                ptr: STRIP_CLOTHES_CATS.as_ptr(),
                count: STRIP_CLOTHES_CATS.len() as u32,
                _pad: 0,
            };
            let remove_cats: extern "system" fn(u64, *const CatSlice16, *mut u8, u8) =
                unsafe { std::mem::transmute(at(REMOVE_CATEGORIES)) };
            IN_OWN_STRIP.store(true, Release);
            remove_cats(ped, &slice, std::ptr::null_mut(), 0x1d);
            IN_OWN_STRIP.store(false, Release);
        }
        applied_any
    }

    #[inline]
    fn ped_cache_key(ped: u64, ent_id: u32, model_h64: u64) -> u64 {
        (u64::from(ent_id) << 32) ^ ((ped >> 4) & 0xFFFF_FFFF) ^ model_h64.rotate_left(17)
    }

    /// Catch-up sweep for `LOCAL_PLAYER` + nearby `PED_POOL` human MetaPeds (`DRESS` with modular
    /// wardrobe fallback so every NPC across bars, clubs, beaches, and missions gets a fursuit).
    fn sweep_live_peds(max_dress: usize) {
        if !is_main_thread() {
            return;
        }
        let mut dressed = 0usize;
        let try_ped = |ped: u64, is_player: bool| -> bool {
            if ped < 0x1_0000 {
                return false;
            }
            let Some(ent_id) = mem_u32(ped as usize + PED_ENTITY_ID_OFF).filter(|&id| id != 0)
            else {
                return false;
            };
            let Some(rec) = mem_u64(ped as usize + 0x20).filter(|&r| r >= 0x1_0000) else {
                return false;
            };
            let Some(model_h64) = mem_u64(rec as usize + 0x60).filter(|&h| h != 0) else {
                return false;
            };
            let key = ped_cache_key(ped, ent_id, model_h64);
            if !is_player
                && let Ok(seen) = swept_peds().try_lock()
                && seen.contains(&key)
            {
                return false;
            }
            if !is_player {
                let is_dead: IsPedDead = unsafe { std::mem::transmute(at(IS_PED_DEAD)) };
                if unsafe { is_dead(ent_id) } != 0 {
                    return false;
                }
            }
            let Some(suit) = resolve_suit_for_live_ped(ped, model_h64) else {
                return false;
            };
            let dress_ok = dress_live_ped_now(ped, suit);
            if dress_ok {
                note_dress_ok_model(model_h64);
            }
            let ok = dress_ok || {
                let raw_mp = get_metaped_type_main(model_h64);
                apply_wardrobe_fursuit_fallback(ped, suit, raw_mp)
            };
            if ok {
                if is_player {
                    LAST_DRESSED_PLAYER_PED.store(ped, Release);
                }
                if let Ok(mut seen) = swept_peds().try_lock() {
                    if seen.len() >= 1024 {
                        seen.clear();
                    }
                    seen.insert(key);
                }
                SWEEP_DRESSED.fetch_add(1, Relaxed);
                return true;
            }
            false
        };

        if let Some(player) = mem_u64(at(LOCAL_PLAYER)).filter(|&p| p >= 0x1_0000)
            && LAST_DRESSED_PLAYER_PED.load(Acquire) != player
        {
            let _ = try_ped(player, true);
        }

        let Some(pool) = mem_u64(at(PED_POOL)).filter(|&p| p >= 0x1_0000) else {
            return;
        };
        let (Some(storage), Some(elem_size), Some(max_count), Some(flags_ptr)) = (
            mem_u64(pool as usize),
            mem_u32(pool as usize + 0x08),
            mem_u32(pool as usize + 0x0c),
            mem_u64(pool as usize + 0x28),
        ) else {
            return;
        };
        if storage < 0x1_0000
            || flags_ptr < 0x1_0000
            || !(64..=32_768).contains(&elem_size)
            || max_count == 0
            || max_count > 4096
        {
            return;
        }
        let valid_mask = mem_u32(pool as usize + 0x30).unwrap_or(0);
        let elem = u64::from(elem_size);
        for idx in 0..u64::from(max_count) {
            if dressed >= max_dress {
                break;
            }
            let Some(fl) = mem_u32((flags_ptr + idx * 4) as usize) else {
                continue;
            };
            let live = if valid_mask != 0 {
                (fl & valid_mask) == valid_mask
            } else {
                fl != 0
            };
            if !live {
                continue;
            }
            if try_ped(storage + idx * elem, false) {
                dressed += 1;
            }
        }
    }

    // --- Hook #1: APPLY_OUTFIT (0x0277_8520) ---
    // Instant backend intercept for protagonists, NPCs, cutscenes, missions & wardrobe changes.
    unsafe extern "C" fn outfit_entered(regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        if regs.rcx < 0x1_0000 || regs.rdx < 0x1_0000 {
            return;
        }
        if is_main_thread() {
            let _ = step_fursuit_streaming();
            seed_model_class_map_once();
        }
        // Leave single-item additive props (kind == 1: parachute, duffel bag) untouched.
        if mem_u8(regs.rdx as usize + 8).is_some_and(|k| (k & 0x0f) == 1) {
            return;
        }
        let Some(rec) = mem_u64(regs.rcx as usize + 0x20).filter(|&r| r >= 0x1_0000) else {
            return;
        };
        let Some(model_h64) = mem_u64(rec as usize + 0x60).filter(|&h| h != 0) else {
            return;
        };
        // Only intercept `APPLY_OUTFIT` with `FURVERTS_KEY` on Lucia, Jason, or models proven
        // compatible with `FURVERTS_KEY` `DRESS`; incompatible NPC models are handled via the
        // modular wardrobe fallback so no ped ever renders headless/invisible!
        if !is_dress_ok_model(model_h64) {
            return;
        }
        let Some(suit) = resolve_suit_for_live_ped(regs.rcx, model_h64) else {
            return;
        };
        let Some((slot_ptr, slot_id)) = suit_slot_and_id(suit) else {
            return;
        };
        let in_id = mem_u32(regs.rdx as usize).unwrap_or(0);
        if in_id == slot_id {
            return;
        }
        regs.rdx = slot_ptr as u64;
        if let Some(ent_id) = mem_u32(regs.rcx as usize + PED_ENTITY_ID_OFF).filter(|&id| id != 0)
            && let Ok(mut seen) = swept_peds().try_lock()
        {
            if seen.len() >= 1024 {
                seen.clear();
            }
            seen.insert(ped_cache_key(regs.rcx, ent_id, model_h64));
        }
        let n = OUTFIT_INTERCEPTS.fetch_add(1, Relaxed) + 1;
        if n <= 6 || n % 250 == 0 {
            log_line(&format!(
                "APPLY_OUTFIT intercept #{n}: model={model_h64:#018x} -> {suit:?}"
            ));
        }
    }

    // --- Hook #2: BUILD_PED (0x00dc_3fb0) ---
    // Pre-render ped-factory intercept (runs BEFORE drawables are constructed on main & worker threads).
    unsafe extern "C" fn build_entered(regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        if regs.rdx < 0x1_0000 {
            return;
        }
        if is_main_thread() {
            let _ = step_fursuit_streaming();
            seed_model_class_map_once();
        }
        let number = (regs.rcx as u32) & NO_MODEL;
        let Some(rec) = record_of(number) else {
            return;
        };
        let Some(model_h64) = mem_u64(rec + 0x60).filter(|&h| h != 0) else {
            return;
        };
        // Only swap pre-render inside `BUILD_PED` for Lucia, Jason, and verified `DRESS`-compatible
        // models so NPCs whose `CModelInfo` rejects `FURVERTS_KEY` never build half-invisible.
        if !is_dress_ok_model(model_h64) {
            return;
        }
        let Some(suit) = resolve_suit_for_build(model_h64, rec) else {
            return;
        };
        let Some((slot_ptr, slot_id)) = suit_slot_and_id(suit) else {
            return;
        };
        let in_id = mem_u32(regs.rdx as usize).unwrap_or(0);
        if in_id == slot_id {
            return;
        }
        regs.rdx = slot_ptr as u64;
        let n = BUILD_INTERCEPTS.fetch_add(1, Relaxed) + 1;
        if n <= 6 || n % 250 == 0 {
            log_line(&format!(
                "BUILD_PED pre-render intercept #{n}: model={model_h64:#018x} -> {suit:?}"
            ));
        }
    }

    // --- Hook #3: WRAPPER_DRESS_SITE (0x019e_4ec8) ---
    // Anti-flicker repeat filter so ambient/cutscene loops don't spam redundant re-dresses.
    unsafe extern "C" fn dress_called(regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        regs.rax = 0;
        if regs.rcx < 0x1_0000 || regs.rdx < 0x1_0000 {
            return;
        }
        let Some(rec) = mem_u64(regs.rcx as usize + 0x20).filter(|&r| r >= 0x1_0000) else {
            return;
        };
        let Some(model_h64) = mem_u64(rec as usize + 0x60).filter(|&h| h != 0) else {
            return;
        };
        // Only intercept `APPLY_OUTFIT` with `FURVERTS_KEY` on Lucia, Jason, or models proven
        // compatible with `FURVERTS_KEY` `DRESS`; incompatible NPC models are handled via the
        // modular wardrobe fallback so no ped ever renders headless/invisible!
        if !is_dress_ok_model(model_h64) {
            return;
        }
        let Some(suit) = resolve_suit_for_live_ped(regs.rcx, model_h64) else {
            return;
        };
        let Some((slot_ptr, slot_id)) = suit_slot_and_id(suit) else {
            return;
        };
        let mut look_bytes = [0u8; 12];
        if !mem_bytes(regs.rdx as usize, &mut look_bytes) {
            return;
        }
        let in_id = u32::from_le_bytes([look_bytes[0], look_bytes[1], look_bytes[2], look_bytes[3]]);
        if in_id == slot_id || (look_bytes[8] & 0x0f) == 1 {
            return;
        }
        let target_u64 = mem_u64(slot_ptr).unwrap_or(0);
        let rkey = RepeatKey::from_raw(
            regs.rcx,
            &look_bytes,
            regs.r8 as u8,
            regs.r9 as u32,
            target_u64,
        );
        if let Ok(mut guard) = REPEAT_GUARD.try_lock()
            && guard.should_skip(rkey, Instant::now())
        {
            regs.rax = 1;
            REPEAT_SKIPS.fetch_add(1, Relaxed);
        }
    }

    // --- Hook #4: CREATE_PLAYER (0x0267_38d0) ---
    // Captures MAIN_TID on session frame 0 and starts streaming Chase & Lioness immediately.
    unsafe extern "C" fn create_entered(_regs: *mut Regs) {
        if IN_TICK.load(Relaxed) {
            return;
        }
        let tid = unsafe { GetCurrentThreadId() };
        let _ = MAIN_TID.compare_exchange(0, tid, Relaxed, Relaxed);

        MODEL_MAP_SEEDED.store(false, Release);
        INITIAL_SWEEP_DONE.store(false, Release);
        LAST_DRESSED_PLAYER_PED.store(0, Release);
        RENDER_PHASES_STARTED.store(true, Release);
        SESSION_LOADING.store(true, Release);
        PLAYER_READY_TICK.store(0, Release);
        if let Ok(mut map) = model_class_map().try_write() {
            map.clear();
        }
        if let Ok(mut seen) = swept_peds().try_lock() {
            seen.clear();
        }
        if let Ok(mut g) = REPEAT_GUARD.try_lock() {
            g.clear();
        }
        CHASE_LOOK_PTR.store(0, Release);
        LIONESS_LOOK_PTR.store(0, Release);
        CHASE_LOOK_ID.store(0, Release);
        LIONESS_LOOK_ID.store(0, Release);
        if let Ok(mut st) = STREAM_STATE.try_lock() {
            st.need_session_release = true;
            st.chase.ready = false;
            st.chase.slot_ptr = 0;
            st.lioness.ready = false;
            st.lioness.slot_ptr = 0;
        }
        log_line(&format!("CREATE_PLAYER session boot (main_tid={tid}) — starting Chase & Lioness preload"));
        if is_main_thread() {
            let _ = step_fursuit_streaming();
            seed_model_class_map_once();
        }
    }

    // --- Hook #5: EVERY_FRAME_SITE (0x021f_1fe4 -> 0x00c4_ce10) ---
    // Advances async streaming until Chase & Lioness are pinned, pre-classifies models, and
    // sweeps any early-spawned peds.
    unsafe extern "C" fn tick(_regs: *mut Regs) {
        let tid = unsafe { GetCurrentThreadId() };
        if MAIN_TID.load(Relaxed) != tid {
            MAIN_TID.store(tid, Relaxed);
        }
        let t = TICKS.fetch_add(1, Relaxed);
        if t == 0 {
            log_line(&format!("main simulation tick active (main_tid={tid})"));
        }
        if IN_TICK.swap(true, Relaxed) {
            return;
        }
        let (chase_ok, lioness_ok) = step_fursuit_streaming();
        if chase_ok && lioness_ok {
            seed_model_class_map_once();
            if !INITIAL_SWEEP_DONE.swap(true, AcqRel) {
                sweep_live_peds(64);
            } else if t % 4 == 1 {
                // Smooth low-overhead catch-up for newly spawned nearby NPCs & player switches.
                sweep_live_peds(14);
            }
            let player = mem_u64(at(LOCAL_PLAYER)).unwrap_or(0);
            if player >= 0x1_0000 && LAST_DRESSED_PLAYER_PED.load(Acquire) == player {
                let _ = PLAYER_READY_TICK.compare_exchange(0, t.max(1), AcqRel, Acquire);
                SESSION_LOADING.store(false, Release);
            }
        }
        IN_TICK.store(false, Relaxed);
    }

    /// Optional Hook #9 (`frame_render_phases_create`): immediately switches the splash overlay
    /// from the Title Menu feathered mode to 100% full-screen Loading slides.
    unsafe extern "C" fn render_phases_entered(_regs: *mut Regs) {
        RENDER_PHASES_STARTED.store(true, Release);
        SESSION_LOADING.store(true, Release);
        PLAYER_READY_TICK.store(0, Release);
    }

    /// Lock-free splash phase query consumed by `splash::win` (~30 Hz while visible, 4 Hz idle).
    pub fn current_splash_phase() -> crate::splash::SplashPhase {
        use crate::splash::SplashPhase;
        if !HOOKS_INSTALLED.load(Acquire) || BASE.load(Relaxed) == 0 {
            return SplashPhase::TitleMenu;
        }
        let player = mem_u64(at(LOCAL_PLAYER)).unwrap_or(0);
        let dressed = LAST_DRESSED_PLAYER_PED.load(Acquire);
        let ready_at = PLAYER_READY_TICK.load(Acquire);
        let cur_tick = TICKS.load(Relaxed);
        if player >= 0x1_0000
            && dressed == player
            && ready_at != 0
            && cur_tick.saturating_sub(ready_at) >= 18
        {
            return SplashPhase::Hidden;
        }
        if RENDER_PHASES_STARTED.load(Acquire) || SESSION_LOADING.load(Acquire) {
            return SplashPhase::Loading;
        }
        SplashPhase::TitleMenu
    }

    // --- Hook #6: CUTSCENE_HIDE_CATS_TARGET (0x006e_8df0, skippable) ---
    // Keeps Chase & Lioness fursuit heads/masks visible inside cutscenes, cars, and interiors for EVERY MetaPed.
    unsafe extern "C" fn cutscene_hide_cats_called(regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        regs.rax = 0;
        if ped_has_metaped(regs.rcx) {
            regs.rax = 1;
            CUTSCENE_SHIELD_HITS.fetch_add(1, Relaxed);
        }
    }

    // --- Hook #7: REMOVE_CATEGORIES (0x027a_b720, skippable) ---
    // Strips mask/headgear/costume categories from script removals across EVERY MetaPed.
    unsafe extern "C" fn remove_categories_entered(regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        regs.rax = 0;
        if IN_OWN_STRIP.load(Acquire) || regs.rdx < 0x1_0000 || !ped_has_metaped(regs.rcx) {
            return;
        }
        let Some(ptr) = mem_u64(regs.rdx as usize).filter(|&p| p >= 0x1_0000) else {
            return;
        };
        let Some(count) = mem_u32(regs.rdx as usize + 8).filter(|&c| c > 0 && c <= 64) else {
            return;
        };
        let mut raw = [0u32; 64];
        for i in 0..count as usize {
            let Some(h) = mem_u32(ptr as usize + i * 4) else {
                return;
            };
            raw[i] = h;
        }
        let mut kept = [0u32; 64];
        let (kept_len, stripped) = filter_protected_cutscene_cats(&raw[..count as usize], &mut kept);
        if !stripped {
            return;
        }
        CUTSCENE_SHIELD_HITS.fetch_add(1, Relaxed);
        if kept_len == 0 {
            regs.rax = 1;
            return;
        }
        let idx = FILTERED_CAT_RING_IDX.fetch_add(1, Relaxed) & 7;
        let slot_ptr = unsafe {
            let slot = &mut *std::ptr::addr_of_mut!(FILTERED_CAT_RING[idx]);
            slot.items[..kept_len].copy_from_slice(&kept[..kept_len]);
            slot.ptr = slot.items.as_ptr() as u64;
            slot.count = kept_len as u32;
            slot.pad = 0;
            slot as *const FilteredCatSlot as u64
        };
        regs.rdx = slot_ptr;
    }

    // --- Hook #8: REMOVE_SINGLE_CAT (0x027a_b790, skippable) ---
    // Blocks single-category / single-item removals of fursuit masks, hats, and bodies globally.
    unsafe extern "C" fn remove_single_cat_entered(regs: *mut Regs) {
        let regs = unsafe { &mut *regs };
        regs.rax = 0;
        if is_protected_cat_or_item(regs.rdx as u32) {
            regs.rax = 1;
            CUTSCENE_SHIELD_HITS.fetch_add(1, Relaxed);
        }
    }

    fn install_hooks(base: usize) -> Result<(usize, usize), String> {
        BASE.store(base, Relaxed);
        let mut patches = Vec::with_capacity(8);
        let mut chained_count = 0usize;
        let mut push = |res: Result<(Patch, bool), String>| -> Result<(), String> {
            let (p, chained) = res?;
            if chained {
                chained_count += 1;
            }
            patches.push(p);
            Ok(())
        };

        push(hook_entry(
            base + APPLY_OUTFIT,
            &APPLY_OUTFIT_PROLOGUE,
            outfit_entered,
            "kids apply_outfit",
        ))?;
        push(hook_entry(
            base + BUILD_PED,
            &BUILD_PED_PROLOGUE,
            build_entered,
            "kids build_ped",
        ))?;
        push(redirect_call(
            base + WRAPPER_DRESS_SITE,
            base + APPLY_OUTFIT,
            dress_called,
            true,
            "kids repeat_filter",
        ))?;
        push(hook_entry(
            base + CREATE_PLAYER,
            &CREATE_PLAYER_PROLOGUE,
            create_entered,
            "kids create_player",
        ))?;
        push(redirect_call(
            base + EVERY_FRAME_SITE,
            base + EVERY_FRAME_TARGET,
            tick,
            false,
            "kids tick",
        ))?;

        for opt in [
            hook_entry_skippable(
                base + CUTSCENE_HIDE_CATS_TARGET,
                &CUTSCENE_HIDE_CATS_PROLOGUE,
                cutscene_hide_cats_called,
                "kids cutscene_hide_cats",
            ),
            hook_entry_skippable(
                base + REMOVE_CATEGORIES,
                &REMOVE_CATEGORIES_PROLOGUE,
                remove_categories_entered,
                "kids remove_categories",
            ),
            hook_entry_skippable(
                base + REMOVE_SINGLE_CAT,
                &REMOVE_SINGLE_CAT_PROLOGUE,
                remove_single_cat_entered,
                "kids remove_single_cat",
            ),
            hook_entry(
                base + RENDER_PHASES_CREATE,
                &RENDER_PHASES_CREATE_PROLOGUE,
                render_phases_entered,
                "kids render_phases_create",
            ),
        ] {
            if let Ok((p, chained)) = opt {
                if chained {
                    chained_count += 1;
                }
                patches.push(p);
            }
        }
        write_live(&patches)?;
        HOOKS_INSTALLED.store(true, Release);
        Ok((patches.len(), chained_count))
    }

    /// Background bootstrap loop spawned from `DllMain`: attaches automatically to ANY GTA VI
    /// 1.0.2.1 port (VODKA, LarpCity, forks) and chains cleanly onto ANY existing mods.
    pub fn run_bootstrap_thread() {
        log_line("GTA VI Kids & Halal Edition (Under-18 Modest Fursuit Mode) v1.2.1 bootstrap started");
        crate::splash::win::start_once();
        for attempt in 0..600u32 {
            if let Some(base) = find_title_base() {
                match install_hooks(base) {
                    Ok((n, chained)) => {
                        log_line(&format!(
                            "attached to GTA VI 1.0.2.1 @ {base:#x} — installed {n} pure-backend hooks ({chained} chained onto existing mods; Chase & Lioness active everywhere + cutscenes)"
                        ));
                        return;
                    }
                    Err(e) => {
                        log_line(&format!("hook install failed @ {base:#x}: {e}"));
                        return;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(if attempt < 40 { 50 } else { 250 }));
        }
        log_line("timed out waiting for GTA VI 1.0.2.1 title image");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protagonists_and_gender_classification_assign_lioness_and_chase() {
        assert_eq!(
            classify_ped_suit(LUCIA_KEY, 0, true),
            Some(SuitChoice::Lioness)
        );
        assert_eq!(
            classify_ped_suit(JASON_KEY, 1, true),
            Some(SuitChoice::Chase)
        );
        assert_eq!(
            classify_ped_suit(0x1111_2222_3333_4444, 1, true),
            Some(SuitChoice::Lioness)
        );
        assert_eq!(
            classify_ped_suit(0x1111_2222_3333_4444, 0, true),
            Some(SuitChoice::Chase)
        );
        // Unknown mp_type > 1 is skipped in strict BUILD_PED mode, but deterministically swapped
        // once live CMetaPedData confirms it's a human ped.
        assert_eq!(classify_ped_suit(0x1111_2222_3333_4444, 2, true), None);
        assert!(classify_ped_suit(0x1111_2222_3333_4444, 2, false).is_some());
    }

    #[test]
    fn animals_are_excluded_and_known_female_npcs_always_get_lioness() {
        assert!(!catalog::ANIMAL_MODEL_HASHES.is_empty());
        assert!(catalog::ANIMAL_MODEL_HASHES.windows(2).all(|w| w[0] < w[1]));
        assert!(catalog::FEMALE_NPC_HASHES.windows(2).all(|w| w[0] < w[1]));

        for &animal_h in catalog::ANIMAL_MODEL_HASHES.iter().take(16) {
            assert_eq!(classify_ped_suit(animal_h, 0, true), None);
            assert_eq!(classify_ped_suit(animal_h, 1, false), None);
            assert_eq!(classify_ped_suit(animal_h, 2, false), None);
        }
        for &female_h in catalog::FEMALE_NPC_HASHES.iter().take(16) {
            assert_eq!(
                classify_ped_suit(female_h, 2, true),
                Some(SuitChoice::Lioness)
            );
        }
    }

    #[test]
    fn lod_mask_sanitizer_respects_resident_lod_flags() {
        assert_eq!(adjust_appearance_lod_mask(0x0f, 0x00), None);
        assert_eq!(adjust_appearance_lod_mask(0x0f, 0x01), Some(0x01));
        assert_eq!(adjust_appearance_lod_mask(0x0f, 0x07), Some(0x07));
        assert_eq!(adjust_appearance_lod_mask(0x0f, 0x0f), Some(0x0f));
        assert_eq!(adjust_appearance_lod_mask(0x00, 0x03), Some(0x01));
    }

    #[test]
    fn cutscene_shield_filters_masks_and_fursuit_items_only() {
        let input = [
            0x7505_ef42, // CAT_MASKS -> stripped
            0x1234_5678, // ordinary non-headgear -> kept
            0x596d_bab8, // CAT_COSTUME -> stripped
            0xc698_79c5, // Chase Fox Head -> stripped
            0xdead_beef, // ordinary -> kept
        ];
        let mut out = [0u32; 8];
        let (len, stripped) = filter_protected_cutscene_cats(&input, &mut out);
        assert!(stripped);
        assert_eq!(&out[..len], &[0x1234_5678, 0xdead_beef]);
    }

    #[test]
    fn repeat_guard_stops_flicker_loops_without_blocking_first_apply() {
        let mut guard = RepeatGuard::new();
        let t0 = Instant::now();
        let look = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x04, 0, 1, 0];
        let k = RepeatKey::from_raw(0x2000_0000, &look, 2, 0, 0xb39a_ae8e_a4b6_b621);
        assert!(!guard.should_skip(k, t0));
        assert!(guard.should_skip(k, t0 + Duration::from_millis(100)));
    }

    #[test]
    fn launcher_executables_are_excluded() {
        assert!(should_skip_process_name("vodka-launcher.exe"));
        assert!(should_skip_process_name("larp-launcher.exe"));
        assert!(should_skip_process_name("m0-vodka-booster.exe"));
        assert!(should_skip_process_name("m0-mod-menu-setup.exe"));
        assert!(!should_skip_process_name("vodka.exe"));
        assert!(!should_skip_process_name("larp.exe"));
        assert!(!should_skip_process_name("slaktarn.exe"));
    }

    #[test]
    fn rel32_branch_decoder_chains_positive_and_negative_detours() {
        let site: usize = 0x1_4277_8520;
        let forward: i32 = 0x0012_3450;
        let mut e9_fwd = [0xE9u8, 0, 0, 0, 0];
        e9_fwd[1..5].copy_from_slice(&forward.to_le_bytes());
        assert_eq!(
            decode_rel32_branch(site, &e9_fwd, 0xE9),
            Some(site + 5 + 0x0012_3450)
        );
        assert_eq!(decode_rel32_branch(site, &e9_fwd, 0xE8), None);

        let backward: i32 = -0x0004_0000;
        let mut e8_back = [0xE8u8, 0, 0, 0, 0];
        e8_back[1..5].copy_from_slice(&backward.to_le_bytes());
        assert_eq!(
            decode_rel32_branch(site, &e8_back, 0xE8),
            Some(site + 5 - 0x0004_0000)
        );
    }
}

//! **GTA VI Kids Edition (Under-18 Fursuit Mode)**
//!
//! Single drop-in `mods\GTA6KidsEdition.dll` for LarpCity & VODKA (GTA VI 1.0.2.1).
//! Automatically swaps Lucia, Jason, every human NPC, and every cutscene character into
//! **Chase (Fox Fursuit)** & **Apex (Lioness Fursuit)** directly from the RAGE9 backend
//! before rendering—zero menus, zero hotkeys, zero UI overhead.

#![allow(non_snake_case)]

pub mod catalog;
pub mod engine;
pub mod splash;

#[cfg(all(windows, target_arch = "x86_64"))]
mod dll_entry {
    use crate::engine;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use windows_sys::Win32::System::LibraryLoader::{
        DisableThreadLibraryCalls, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW, GetModuleHandleExW,
    };
    use windows_sys::Win32::System::Threading::CreateThread;

    const DLL_PROCESS_ATTACH: u32 = 1;

    fn current_exe_basename_lower() -> Option<String> {
        let mut buf = [0u16; 512];
        let len = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) }
            as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        Some(name.to_ascii_lowercase())
    }

    fn module_dir(hinst: *mut c_void) -> Option<PathBuf> {
        let mut buf = [0u16; 512];
        let len = unsafe { GetModuleFileNameW(hinst, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        let p = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        p.parent().map(PathBuf::from)
    }

    unsafe extern "system" fn bootstrap_entry(param: *mut c_void) -> u32 {
        let _ = std::panic::catch_unwind(|| {
            if current_exe_basename_lower()
                .is_some_and(|name| engine::should_skip_process_name(&name))
            {
                return;
            }
            if !param.is_null()
                && let Some(dir) = module_dir(param)
            {
                engine::win::set_log_dir(dir);
            }
            engine::win::run_bootstrap_thread();
        });
        0
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn DllMain(hinst: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
        if reason != DLL_PROCESS_ATTACH {
            return 1;
        }
        unsafe {
            DisableThreadLibraryCalls(hinst);
            // Pin our HMODULE so live RAGE9 trampolines can never be unmapped.
            let mut pinned: *mut c_void = std::ptr::null_mut();
            let _ = GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                DllMain as *const u16,
                &mut pinned,
            );
            let h = CreateThread(
                std::ptr::null(),
                0,
                Some(bootstrap_entry),
                hinst,
                0,
                std::ptr::null_mut(),
            );
            if !h.is_null() {
                windows_sys::Win32::Foundation::CloseHandle(h);
            }
        }
        1
    }
}

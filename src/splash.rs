//! Zero-DX12-hook layered Win32 Title & Loading Screen replacement for GTA VI Kids & Halal Edition.
//!
//! Covers GTA VI's title screen characters (top 82% with smooth bottom alpha-fade so menu buttons
//! remain crisp & usable) and expands to 100% full-screen during loading slides with smooth
//! crossfades between embedded Vice City Cat & Fox Family artworks, fading out smoothly the
//! instant gameplay is live and the player is dressed in Chase/Lioness fursuits.
//!
//! Because it uses an owned, click-through `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`
//! Win32 surface instead of hooking `IDXGISwapChain::Present`, it has zero conflicts with ReShade,
//! OptiScaler, AMDNR, Streamline DLSS-G, DLSS 5, HDR10, or M0 Mod Menu, and uses 0% GPU in-game.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplashPhase {
    /// Main menu / boot hold before story loading starts: covers top ~82% with smooth gradient
    /// feather so bottom menu prompts ("Story / Settings / Press A") stay visible & clickable.
    TitleMenu,
    /// Active story/save loading screen: 100% full-screen cycling Vice City Cat & Fox Family slides
    /// with an animated sunset progress strip at the bottom.
    Loading,
    /// In-world gameplay ready & fursuit applied: faded out and completely hidden.
    Hidden,
}

/// Computes the vertical per-row alpha (`0..=255`) for `TitleMenu` vs `Loading` mode.
/// - In `Loading`: every row is `255` (100% opaque).
/// - In `TitleMenu`: top `76%` is `255`, smoothly feathering down to `0` across `76%..=86%`,
///   leaving the bottom `14%` menu/button strip completely transparent and readable!
#[inline]
pub fn row_alpha_for_phase(y: u32, height: u32, phase: SplashPhase) -> u8 {
    if height == 0 {
        return 0;
    }
    match phase {
        SplashPhase::Loading => 255,
        SplashPhase::Hidden => 0,
        SplashPhase::TitleMenu => {
            let solid_end = (height * 76) / 100;
            let fade_end = (height * 86) / 100;
            if y <= solid_end {
                255
            } else if y >= fade_end || fade_end <= solid_end {
                0
            } else {
                let num = fade_end - y;
                let den = fade_end - solid_end;
                ((num * 255) / den).min(255) as u8
            }
        }
    }
}

/// Computes `(crop_x, crop_y, crop_w, crop_h)` in source coordinates for aspect-fill (`cover`)
/// rendering with a subtle Ken Burns zoom factor (`zoom >= 1.0`, e.g. `1.00..=1.05`).
pub fn compute_cover_crop(
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    zoom: f32,
) -> (f32, f32, f32, f32) {
    let sw = src_w.max(1) as f32;
    let sh = src_h.max(1) as f32;
    let dw = dst_w.max(1) as f32;
    let dh = dst_h.max(1) as f32;
    let src_aspect = sw / sh;
    let dst_aspect = dw / dh;

    let (base_w, base_h) = if src_aspect > dst_aspect {
        (sh * dst_aspect, sh)
    } else {
        (sw, sw / dst_aspect)
    };
    let z = zoom.clamp(1.0, 1.25);
    let cw = (base_w / z).clamp(1.0, sw);
    let ch = (base_h / z).clamp(1.0, sh);
    let cx = (sw - cw) * 0.5;
    let cy = (sh - ch) * 0.42; // slight upward bias keeps character faces centered cleanly
    (cx, cy, cw, ch)
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub mod win {
    use super::*;
    use crate::engine;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        ClientToScreen, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDC, HBITMAP, HDC, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::System::Threading::{CreateThread, GetCurrentProcessId};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows,
        GW_HWNDPREV, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindow,
        GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IsIconic, IsWindow,
        IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, RegisterClassExW, SW_HIDE,
        SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow,
        TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
    };

    static SLIDE_1_JPG: &[u8] = include_bytes!("../assets/loading_1.jpg");
    static SLIDE_2_JPG: &[u8] = include_bytes!("../assets/loading_2.jpg");
    static SPLASH_STARTED: AtomicBool = AtomicBool::new(false);

    const SPLASH_CLASS_NAME: &[u16] = &[
        b'G' as u16, b'T' as u16, b'A' as u16, b'6' as u16, b'K' as u16, b'i' as u16, b'd' as u16,
        b's' as u16, b'S' as u16, b'p' as u16, b'l' as u16, b'a' as u16, b's' as u16, b'h' as u16,
        0,
    ];
    const VK_PAUSE: i32 = 0x13;

    // --- Dynamic GDI+ + OLE32 JPEG Decoder (zero extra crate dependencies) ---
    #[repr(C)]
    struct GdiplusStartupInput {
        version: u32,
        debug_event_cb: usize,
        suppress_bg_thread: i32,
        suppress_ext_codecs: i32,
    }

    #[repr(C)]
    struct GpRect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    #[repr(C)]
    struct BitmapData {
        width: u32,
        height: u32,
        stride: i32,
        pixel_format: i32,
        scan0: *mut u8,
        reserved: usize,
    }

    const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
    const IMAGE_LOCK_MODE_READ: u32 = 1;
    const GMEM_MOVEABLE: u32 = 0x0002;

    struct DecodedImage {
        w: u32,
        h: u32,
        /// Packed `0x00RRGGBB` / `BGRA` little-endian pixels (alpha = 255).
        bgra: Vec<u32>,
    }

    fn load_proc(dll_w: &[u16], sym: &[u8]) -> Option<usize> {
        let h = unsafe { LoadLibraryW(dll_w.as_ptr()) };
        if h.is_null() {
            return None;
        }
        let p = unsafe { GetProcAddress(h, sym.as_ptr()) }?;
        Some(p as usize)
    }

    fn decode_jpegs_via_gdiplus(slides: &[&[u8]]) -> Vec<DecodedImage> {
        let gdiplus_w: Vec<u16> = "gdiplus.dll\0".encode_utf16().collect();
        let ole32_w: Vec<u16> = "ole32.dll\0".encode_utf16().collect();
        let kernel32_w: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();

        type GpStartup =
            unsafe extern "system" fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> i32;
        type GpShutdown = unsafe extern "system" fn(usize);
        type GpFromStream = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        type GpGetDim = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        type GpLockBits = unsafe extern "system" fn(
            *mut c_void,
            *const GpRect,
            u32,
            i32,
            *mut BitmapData,
        ) -> i32;
        type GpUnlockBits = unsafe extern "system" fn(*mut c_void, *mut BitmapData) -> i32;
        type GpDispose = unsafe extern "system" fn(*mut c_void) -> i32;
        type CreateStreamOnHGlobalFn =
            unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32;
        type GlobalAllocFn = unsafe extern "system" fn(u32, usize) -> *mut c_void;
        type GlobalLockFn = unsafe extern "system" fn(*mut c_void) -> *mut c_void;
        type GlobalUnlockFn = unsafe extern "system" fn(*mut c_void) -> i32;
        type GlobalFreeFn = unsafe extern "system" fn(*mut c_void) -> *mut c_void;

        let (
            Some(p_start),
            Some(p_stop),
            Some(p_from_stream),
            Some(p_get_w),
            Some(p_get_h),
            Some(p_lock),
            Some(p_unlock),
            Some(p_dispose),
            Some(p_create_stream),
            Some(p_galloc),
            Some(p_glock),
            Some(p_gunlock),
            Some(p_gfree),
        ) = (
            load_proc(&gdiplus_w, b"GdiplusStartup\0"),
            load_proc(&gdiplus_w, b"GdiplusShutdown\0"),
            load_proc(&gdiplus_w, b"GdipCreateBitmapFromStream\0"),
            load_proc(&gdiplus_w, b"GdipGetImageWidth\0"),
            load_proc(&gdiplus_w, b"GdipGetImageHeight\0"),
            load_proc(&gdiplus_w, b"GdipBitmapLockBits\0"),
            load_proc(&gdiplus_w, b"GdipBitmapUnlockBits\0"),
            load_proc(&gdiplus_w, b"GdipDisposeImage\0"),
            load_proc(&ole32_w, b"CreateStreamOnHGlobal\0"),
            load_proc(&kernel32_w, b"GlobalAlloc\0"),
            load_proc(&kernel32_w, b"GlobalLock\0"),
            load_proc(&kernel32_w, b"GlobalUnlock\0"),
            load_proc(&kernel32_w, b"GlobalFree\0"),
        )
        else {
            return Vec::new();
        };

        let gp_startup: GpStartup = unsafe { std::mem::transmute(p_start) };
        let gp_shutdown: GpShutdown = unsafe { std::mem::transmute(p_stop) };
        let gp_from_stream: GpFromStream = unsafe { std::mem::transmute(p_from_stream) };
        let gp_get_w: GpGetDim = unsafe { std::mem::transmute(p_get_w) };
        let gp_get_h: GpGetDim = unsafe { std::mem::transmute(p_get_h) };
        let gp_lock: GpLockBits = unsafe { std::mem::transmute(p_lock) };
        let gp_unlock: GpUnlockBits = unsafe { std::mem::transmute(p_unlock) };
        let gp_dispose: GpDispose = unsafe { std::mem::transmute(p_dispose) };
        let create_stream: CreateStreamOnHGlobalFn =
            unsafe { std::mem::transmute(p_create_stream) };
        let g_alloc: GlobalAllocFn = unsafe { std::mem::transmute(p_galloc) };
        let g_lock: GlobalLockFn = unsafe { std::mem::transmute(p_glock) };
        let g_unlock: GlobalUnlockFn = unsafe { std::mem::transmute(p_gunlock) };
        let g_free: GlobalFreeFn = unsafe { std::mem::transmute(p_gfree) };

        let mut token = 0usize;
        let input = GdiplusStartupInput {
            version: 1,
            debug_event_cb: 0,
            suppress_bg_thread: 0,
            suppress_ext_codecs: 0,
        };
        if unsafe { gp_startup(&mut token, &input, std::ptr::null_mut()) } != 0 {
            return Vec::new();
        }

        let mut out = Vec::with_capacity(slides.len());
        for &bytes in slides {
            let hmem = unsafe { g_alloc(GMEM_MOVEABLE, bytes.len()) };
            if hmem.is_null() {
                continue;
            }
            let ptr = unsafe { g_lock(hmem) };
            if ptr.is_null() {
                unsafe { g_free(hmem) };
                continue;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
                g_unlock(hmem);
            }
            let mut stream: *mut c_void = std::ptr::null_mut();
            if unsafe { create_stream(hmem, 1, &mut stream) } != 0 || stream.is_null() {
                unsafe { g_free(hmem) };
                continue;
            }
            let mut bmp: *mut c_void = std::ptr::null_mut();
            let status = unsafe { gp_from_stream(stream, &mut bmp) };
            // Release IStream COM object (vtable slot 2 = Release).
            unsafe {
                let vtbl = *(stream as *const *const usize);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtbl.add(2));
                let _ = release(stream);
            }
            if status != 0 || bmp.is_null() {
                continue;
            }
            let (mut w, mut h) = (0u32, 0u32);
            unsafe {
                let _ = gp_get_w(bmp, &mut w);
                let _ = gp_get_h(bmp, &mut h);
            }
            if w > 0 && h > 0 && w <= 4096 && h <= 4096 {
                let rect = GpRect {
                    x: 0,
                    y: 0,
                    w: w as i32,
                    h: h as i32,
                };
                let mut data = BitmapData {
                    width: 0,
                    height: 0,
                    stride: 0,
                    pixel_format: 0,
                    scan0: std::ptr::null_mut(),
                    reserved: 0,
                };
                if unsafe {
                    gp_lock(
                        bmp,
                        &rect,
                        IMAGE_LOCK_MODE_READ,
                        PIXEL_FORMAT_32BPP_ARGB,
                        &mut data,
                    )
                } == 0
                    && !data.scan0.is_null()
                {
                    let mut bgra = vec![0u32; (w as usize) * (h as usize)];
                    let stride = data.stride;
                    for y in 0..h as usize {
                        let row_ptr = unsafe { data.scan0.offset((y as isize) * (stride as isize)) };
                        let row_slice =
                            unsafe { std::slice::from_raw_parts(row_ptr as *const u32, w as usize) };
                        let dst = &mut bgra[y * (w as usize)..(y + 1) * (w as usize)];
                        dst.copy_from_slice(row_slice);
                    }
                    unsafe { gp_unlock(bmp, &mut data) };
                    out.push(DecodedImage { w, h, bgra });
                }
            }
            unsafe { gp_dispose(bmp) };
        }
        unsafe { gp_shutdown(token) };
        out
    }

    // --- Game Window Finder ---
    struct FindCtx {
        pid: u32,
        best_hwnd: HWND,
        best_area: i64,
    }

    unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut FindCtx) };
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut wpid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut wpid) };
        if wpid != ctx.pid {
            return 1;
        }
        let mut cls = [0u16; 64];
        let clen = unsafe { GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) } as usize;
        if clen > 0 {
            let s = String::from_utf16_lossy(&cls[..clen]);
            if s == "GTA6KidsSplash" || s == "ConsoleWindowClass" {
                return 1;
            }
        }
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetClientRect(hwnd, &mut rc) } == 0 {
            return 1;
        }
        let w = i64::from(rc.right - rc.left);
        let h = i64::from(rc.bottom - rc.top);
        if w >= 320 && h >= 200 && w * h > ctx.best_area {
            ctx.best_area = w * h;
            ctx.best_hwnd = hwnd;
        }
        1
    }

    fn find_game_window() -> Option<HWND> {
        let mut ctx = FindCtx {
            pid: unsafe { GetCurrentProcessId() },
            best_hwnd: std::ptr::null_mut(),
            best_area: 0,
        };
        unsafe {
            EnumWindows(Some(enum_windows_cb), (&mut ctx as *mut FindCtx) as LPARAM);
        }
        if ctx.best_hwnd.is_null() {
            None
        } else {
            Some(ctx.best_hwnd)
        }
    }

    // --- Layered Surface State ---
    struct DibSurface {
        hdc: HDC,
        bmp: HBITMAP,
        old: *mut c_void,
        pixels: *mut u32,
        w: u32,
        h: u32,
    }

    impl DibSurface {
        fn new(w: u32, h: u32) -> Option<Self> {
            let screen_dc = unsafe { GetDC(std::ptr::null_mut()) };
            if screen_dc.is_null() {
                return None;
            }
            let hdc = unsafe { CreateCompatibleDC(screen_dc) };
            unsafe { ReleaseDC(std::ptr::null_mut(), screen_dc) };
            if hdc.is_null() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [unsafe { std::mem::zeroed() }],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = unsafe {
                CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0)
            };
            if bmp.is_null() || bits.is_null() {
                unsafe { DeleteDC(hdc) };
                return None;
            }
            let old = unsafe { SelectObject(hdc, bmp) };
            Some(Self {
                hdc,
                bmp,
                old,
                pixels: bits.cast::<u32>(),
                w,
                h,
            })
        }

        fn as_slice_mut(&mut self) -> &mut [u32] {
            unsafe { std::slice::from_raw_parts_mut(self.pixels, (self.w as usize) * (self.h as usize)) }
        }
    }

    impl Drop for DibSurface {
        fn drop(&mut self) {
            unsafe {
                if !self.old.is_null() {
                    SelectObject(self.hdc, self.old);
                }
                if !self.bmp.is_null() {
                    DeleteObject(self.bmp);
                }
                if !self.hdc.is_null() {
                    DeleteDC(self.hdc);
                }
            }
        }
    }

    #[inline]
    fn sample_nearest_fast(img: &DecodedImage, sx: u32, sy: u32) -> u32 {
        let x = sx.min(img.w - 1) as usize;
        let y = sy.min(img.h - 1) as usize;
        img.bgra[y * (img.w as usize) + x]
    }

    /// Blends two BGRA pixels (`blend_256`: 0 = a, 256 = b) and premultiplies by `alpha` (`0..=255`).
    #[inline]
    fn blend_premul(a: u32, b: u32, blend_256: u32, alpha: u32) -> u32 {
        if alpha == 0 {
            return 0;
        }
        let inv = 256 - blend_256;
        let bl = (((a & 0xFF) * inv + (b & 0xFF) * blend_256) >> 8) * alpha / 255;
        let gr = ((((a >> 8) & 0xFF) * inv + ((b >> 8) & 0xFF) * blend_256) >> 8) * alpha / 255;
        let rd = ((((a >> 16) & 0xFF) * inv + ((b >> 16) & 0xFF) * blend_256) >> 8) * alpha / 255;
        (alpha << 24) | (rd << 16) | (gr << 8) | bl
    }

    fn render_frame(
        surf: &mut DibSurface,
        slides: &[DecodedImage],
        phase: SplashPhase,
        elapsed_s: f32,
    ) {
        let dw = surf.w;
        let dh = surf.h;
        if slides.is_empty() || dw == 0 || dh == 0 {
            return;
        }
        let (idx_a, idx_b, blend_256, zoom) = if slides.len() >= 2 && phase == SplashPhase::Loading {
            let cycle = 7.5f32;
            let pos = (elapsed_s / cycle) % (slides.len() as f32);
            let a = (pos.floor() as usize) % slides.len();
            let b = (a + 1) % slides.len();
            let frac = pos.fract();
            // Crossfade across the final 1.2s of each 7.5s slide.
            let xfade = if frac > 0.84 {
                (((frac - 0.84) / 0.16) * 256.0).clamp(0.0, 256.0) as u32
            } else {
                0
            };
            let z = 1.0 + frac * 0.045;
            (a, b, xfade, z)
        } else {
            let z = 1.0 + ((elapsed_s * 0.18).sin() * 0.5 + 0.5) * 0.025;
            (0, 0, 0, z)
        };

        let img_a = &slides[idx_a];
        let img_b = &slides[idx_b];
        let (cx_a, cy_a, cw_a, ch_a) = compute_cover_crop(img_a.w, img_a.h, dw, dh, zoom);
        let (cx_b, cy_b, cw_b, ch_b) = compute_cover_crop(img_b.w, img_b.h, dw, dh, 1.0);

        // Precompute horizontal source x indices in 16.16 fixed point for ultra-fast rendering.
        let mut x_map_a = vec![0u32; dw as usize];
        let mut x_map_b = vec![0u32; dw as usize];
        let step_xa = cw_a / (dw as f32);
        let step_xb = cw_b / (dw as f32);
        for x in 0..dw as usize {
            x_map_a[x] = (cx_a + (x as f32) * step_xa) as u32;
            x_map_b[x] = (cx_b + (x as f32) * step_xb) as u32;
        }

        let step_ya = ch_a / (dh as f32);
        let step_yb = ch_b / (dh as f32);
        let buf = surf.as_slice_mut();

        for y in 0..dh {
            let alpha = u32::from(row_alpha_for_phase(y, dh, phase));
            let row = &mut buf[(y as usize) * (dw as usize)..((y + 1) as usize) * (dw as usize)];
            if alpha == 0 {
                row.fill(0);
                continue;
            }
            let sy_a = (cy_a + (y as f32) * step_ya) as u32;
            if blend_256 == 0 {
                let row_src_off = (sy_a.min(img_a.h - 1) as usize) * (img_a.w as usize);
                if alpha == 255 {
                    for x in 0..dw as usize {
                        let px = img_a.bgra[row_src_off + (x_map_a[x].min(img_a.w - 1) as usize)];
                        row[x] = px | 0xFF00_0000;
                    }
                } else {
                    for x in 0..dw as usize {
                        let px = img_a.bgra[row_src_off + (x_map_a[x].min(img_a.w - 1) as usize)];
                        row[x] = blend_premul(px, px, 0, alpha);
                    }
                }
            } else {
                let sy_b = (cy_b + (y as f32) * step_yb) as u32;
                for x in 0..dw as usize {
                    let pa = sample_nearest_fast(img_a, x_map_a[x], sy_a);
                    let pb = sample_nearest_fast(img_b, x_map_b[x], sy_b);
                    row[x] = blend_premul(pa, pb, blend_256, alpha);
                }
            }
        }

        // Sleek Vice City sunset loading progress bar at the very bottom during full-screen Loading.
        if phase == SplashPhase::Loading && dh >= 40 && dw >= 160 {
            let bar_h = (dh / 140).clamp(4, 8);
            let bar_y0 = dh.saturating_sub(bar_h + 10);
            let margin = dw / 10;
            let bar_w = dw.saturating_sub(margin * 2).max(1);
            let sweep_w = (bar_w / 4).max(24);
            let travel = bar_w + sweep_w;
            let head = ((elapsed_s * 0.55).fract() * (travel as f32)) as i32 - (sweep_w as i32);

            for y in bar_y0..(bar_y0 + bar_h).min(dh) {
                let row = &mut buf[(y as usize) * (dw as usize)..((y + 1) as usize) * (dw as usize)];
                for i in 0..bar_w {
                    let x = (margin + i) as usize;
                    let rel = (i as i32) - head;
                    if rel >= 0 && rel < sweep_w as i32 {
                        // Vice City neon pink -> warm sunset gold gradient shimmer!
                        let t = (rel as u32) * 255 / (sweep_w.max(1));
                        let r = 255u32;
                        let g = 90 + (t * 130) / 255;
                        let b = 210u32.saturating_sub((t * 140) / 255);
                        row[x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
                    } else {
                        // Dark translucent track behind the bar
                        let orig = row[x];
                        let b = (orig & 0xFF) / 3;
                        let g = ((orig >> 8) & 0xFF) / 3;
                        let r = ((orig >> 16) & 0xFF) / 3;
                        row[x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
                    }
                }
            }
        }
    }

    unsafe extern "system" fn splash_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn run_splash_thread() {
        let slides = decode_jpegs_via_gdiplus(&[SLIDE_1_JPG, SLIDE_2_JPG]);
        if slides.is_empty() {
            engine::win::log_line("splash: GDI+ failed to decode embedded loading artwork — skipping overlay");
            return;
        }
        engine::win::log_line(&format!(
            "splash: decoded {} Vice City Cat & Fox Family loading artworks ({}x{})",
            slides.len(),
            slides[0].w,
            slides[0].h
        ));

        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(splash_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: SPLASH_CLASS_NAME.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        unsafe { RegisterClassExW(&wc) };

        let mut owner_hwnd: HWND = std::ptr::null_mut();
        let mut splash_hwnd: HWND = std::ptr::null_mut();
        let mut surface: Option<DibSurface> = None;
        let mut shown = false;
        let mut was_topmost = false;
        let mut cur_alpha: f32 = 0.0;
        let mut user_hidden = false;
        let mut prev_pause_down = false;
        let start_time = Instant::now();
        let mut last_tick = Instant::now();

        loop {
            // Pump our tiny overlay window's Win32 message queue.
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            if owner_hwnd.is_null() || unsafe { IsWindow(owner_hwnd) } == 0 {
                if !splash_hwnd.is_null() {
                    unsafe { DestroyWindow(splash_hwnd) };
                    splash_hwnd = std::ptr::null_mut();
                    shown = false;
                }
                if let Some(gw) = find_game_window() {
                    owner_hwnd = gw;
                    splash_hwnd = unsafe {
                        CreateWindowExW(
                            WS_EX_LAYERED
                                | WS_EX_TRANSPARENT
                                | WS_EX_NOACTIVATE
                                | WS_EX_TOOLWINDOW,
                            SPLASH_CLASS_NAME.as_ptr(),
                            std::ptr::null(),
                            WS_POPUP,
                            0,
                            0,
                            1,
                            1,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            hinst,
                            std::ptr::null(),
                        )
                    };
                    if !splash_hwnd.is_null() {
                        engine::win::log_line(&format!(
                            "splash: attached click-through loading overlay to game HWND={owner_hwnd:?}"
                        ));
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }
            }

            let dt = last_tick.elapsed().as_secs_f32().clamp(0.005, 0.1);
            last_tick = Instant::now();

            let phase = engine::win::current_splash_phase();

            // `Pause/Break` lets the player toggle/peek behind the title splash if desired.
            if phase != SplashPhase::Hidden {
                let down = (unsafe { GetAsyncKeyState(VK_PAUSE) } as u16 & 0x8000) != 0;
                if down && !prev_pause_down {
                    user_hidden = !user_hidden;
                }
                prev_pause_down = down;
            } else {
                user_hidden = false;
                prev_pause_down = false;
            }

            let fg = unsafe { GetForegroundWindow() };
            let game_visible =
                unsafe { IsWindowVisible(owner_hwnd) != 0 && IsIconic(owner_hwnd) == 0 };
            let game_focused = fg == owner_hwnd || fg == splash_hwnd;

            // Stay visible whenever the game window is unminimized (both fullscreen AND windowed
            // mode, even when the game sits visibly behind a launcher/browser while loading!).
            let want_visible = !user_hidden && game_visible && phase != SplashPhase::Hidden;
            let target_alpha = if want_visible { 255.0 } else { 0.0 };

            // Smooth alpha fade-in (220 ms) and fade-out (350 ms).
            if cur_alpha < target_alpha {
                cur_alpha = (cur_alpha + dt * (255.0 / 0.22)).min(target_alpha);
            } else if cur_alpha > target_alpha {
                cur_alpha = (cur_alpha - dt * (255.0 / 0.35)).max(target_alpha);
            }

            if cur_alpha < 1.0 {
                if shown && !splash_hwnd.is_null() {
                    if was_topmost {
                        unsafe {
                            SetWindowPos(
                                splash_hwnd,
                                HWND_NOTOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                            );
                        }
                        was_topmost = false;
                    }
                    unsafe { ShowWindow(splash_hwnd, SW_HIDE) };
                    shown = false;
                }
                // Release backing DIB memory once gameplay is active so RAM footprint stays tiny!
                if phase == SplashPhase::Hidden && surface.is_some() {
                    surface = None;
                }
                std::thread::sleep(Duration::from_millis(if phase == SplashPhase::Hidden {
                    250
                } else {
                    50
                }));
                continue;
            }

            if splash_hwnd.is_null() {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }

            let mut rc: RECT = unsafe { std::mem::zeroed() };
            if unsafe { GetClientRect(owner_hwnd, &mut rc) } == 0 {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            let w = (rc.right - rc.left).max(0) as u32;
            let h = (rc.bottom - rc.top).max(0) as u32;
            if w < 160 || h < 120 {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            let mut pt = POINT { x: rc.left, y: rc.top };
            unsafe { ClientToScreen(owner_hwnd, &mut pt) };

            if surface.as_ref().is_none_or(|s| s.w != w || s.h != h) {
                surface = DibSurface::new(w, h);
            }
            let Some(ref mut surf) = surface else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };

            let render_phase = if phase == SplashPhase::Hidden {
                SplashPhase::Loading
            } else {
                phase
            };
            render_frame(surf, &slides, render_phase, start_time.elapsed().as_secs_f32());

            let dst_pt = POINT { x: pt.x, y: pt.y };
            let src_pt = POINT { x: 0, y: 0 };
            let sz = SIZE {
                cx: w as i32,
                cy: h as i32,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: cur_alpha.round().clamp(1.0, 255.0) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let screen_dc = unsafe { GetDC(std::ptr::null_mut()) };
            if !screen_dc.is_null() {
                unsafe {
                    UpdateLayeredWindow(
                        splash_hwnd,
                        screen_dc,
                        &dst_pt,
                        &sz,
                        surf.hdc,
                        &src_pt,
                        0,
                        &blend,
                        ULW_ALPHA,
                    );
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                }
            }
            if !shown {
                unsafe { ShowWindow(splash_hwnd, SW_SHOWNOACTIVATE) };
                shown = true;
            }
            // Enforce strict Z-order in BOTH windowed and borderless fullscreen modes:
            // - When the game window has focus, place `splash_hwnd` at `HWND_TOPMOST` so a
            //   windowed/borderless DXGI swapchain can never rise above our cross-thread overlay.
            // - When another app (browser/launcher) has focus in windowed mode, demote out of
            //   `TOPMOST` and sandwich `splash_hwnd` directly above `owner_hwnd` (and strictly
            //   below whatever window sits above `owner_hwnd`) so we cover the game without ever
            //   floating over other apps!
            unsafe {
                if game_focused {
                    SetWindowPos(
                        splash_hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                    was_topmost = true;
                } else {
                    if was_topmost {
                        SetWindowPos(
                            splash_hwnd,
                            HWND_NOTOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                        was_topmost = false;
                    }
                    let above_owner = GetWindow(owner_hwnd, GW_HWNDPREV);
                    if above_owner != splash_hwnd {
                        let insert_after = if above_owner.is_null() {
                            HWND_TOP
                        } else {
                            above_owner
                        };
                        SetWindowPos(
                            splash_hwnd,
                            insert_after,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                    }
                }
            }
            // ~30 FPS animation while splash is visible.
            std::thread::sleep(Duration::from_millis(33));
        }
    }

    unsafe extern "system" fn splash_thread_entry(_param: *mut c_void) -> u32 {
        let _ = std::panic::catch_unwind(run_splash_thread);
        0
    }

    #[cfg(test)]
    pub(super) fn decode_embedded_for_test() -> Vec<(u32, u32)> {
        decode_jpegs_via_gdiplus(&[SLIDE_1_JPG, SLIDE_2_JPG])
            .into_iter()
            .map(|img| (img.w, img.h))
            .collect()
    }

    pub fn start_once() {
        if SPLASH_STARTED.swap(true, Ordering::AcqRel) {
            return;
        }
        unsafe {
            let h = CreateThread(
                std::ptr::null(),
                0,
                Some(splash_thread_entry),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            );
            if !h.is_null() {
                windows_sys::Win32::Foundation::CloseHandle(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_menu_feathers_bottom_menu_bar_while_loading_is_full_opaque() {
        assert_eq!(row_alpha_for_phase(0, 1080, SplashPhase::TitleMenu), 255);
        assert_eq!(row_alpha_for_phase(800, 1080, SplashPhase::TitleMenu), 255);
        let mid = row_alpha_for_phase(875, 1080, SplashPhase::TitleMenu);
        assert!(mid > 20 && mid < 235, "expected smooth feather, got {mid}");
        assert_eq!(row_alpha_for_phase(940, 1080, SplashPhase::TitleMenu), 0);
        assert_eq!(row_alpha_for_phase(1079, 1080, SplashPhase::TitleMenu), 0);

        assert_eq!(row_alpha_for_phase(0, 1080, SplashPhase::Loading), 255);
        assert_eq!(row_alpha_for_phase(1079, 1080, SplashPhase::Loading), 255);
        assert_eq!(row_alpha_for_phase(500, 1080, SplashPhase::Hidden), 0);
    }

    #[test]
    fn cover_crop_handles_ultrawide_and_standard_aspects_within_bounds() {
        for (dw, dh) in [(1920, 1080), (2560, 1440), (3440, 1440), (1920, 1200)] {
            let (cx, cy, cw, ch) = compute_cover_crop(1344, 756, dw, dh, 1.04);
            assert!(cx >= 0.0 && cy >= 0.0);
            assert!(cx + cw <= 1344.01 && cy + ch <= 756.01);
            assert!(cw > 100.0 && ch > 100.0);
        }
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn gdiplus_decodes_both_embedded_loading_artworks() {
        let slides = win::decode_embedded_for_test();
        assert_eq!(slides.len(), 2);
        assert_eq!(slides[0], (1344, 756));
        assert_eq!(slides[1], (1344, 756));
    }
}

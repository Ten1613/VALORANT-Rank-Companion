use crate::accounts::dpapi::unprotect_string_b64;
use crate::accounts::store::{
    capture_current_session, clear_riot_private_settings, restore_session_snapshot, AccountRecord,
    AccountTheme, AutoLoginSettings, LoginMode,
};
use crate::riot::client::{lockfile_path, read_lockfile, RiotClient};
use crate::ui::app::PollerCommand;
use chrono::Local;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

pub const AUTO_LOGIN_STEPS: [&str; 5] = [
    "關閉執行中的 VALORANT / Riot Client",
    "解密本機憑證並套用 Session 快照",
    "啟動 Riot Client 客戶端",
    "驗證帳號憑證與登入狀態",
    "等待本機 lockfile 就緒並同步 HUD",
];

#[derive(Debug, Clone)]
pub struct AutoLoginProgress {
    pub active: bool,
    pub account_id: String,
    pub alias: String,
    pub riot_id: String,
    pub rank_color: String,
    pub theme: AccountTheme,
    pub step_index: usize,
    pub paused_2fa: bool,
    pub done: bool,
    pub error: Option<String>,
    pub logs: Vec<String>,
    pub captured_session_at: Option<i64>,
}

impl Default for AutoLoginProgress {
    fn default() -> Self {
        Self {
            active: false,
            account_id: String::new(),
            alias: String::new(),
            riot_id: String::new(),
            rank_color: "#FF4655".to_string(),
            theme: AccountTheme::Crimson,
            step_index: 0,
            paused_2fa: false,
            done: false,
            error: None,
            logs: Vec::new(),
            captured_session_at: None,
        }
    }
}

pub fn is_riot_client_running() -> bool {
    lockfile_path().map(|p| p.exists()).unwrap_or(false)
}

#[cfg(windows)]
pub fn kill_riot_processes() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    for proc_name in [
        "VALORANT-Win64-Shipping.exe",
        "VALORANT.exe",
        "Riot Client.exe",
        "RiotClientUx.exe",
        "RiotClientServices.exe",
        "RiotClientCrashHandler.exe",
    ] {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", proc_name, "/T"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

#[cfg(not(windows))]
pub fn kill_riot_processes() {}

pub fn spawn_riot_client(path: &str, launch_valorant: bool) -> Result<(), String> {
    if path.trim().is_empty() || !Path::new(path).exists() {
        return Err(format!("找不到 RiotClientServices.exe: {path}"));
    }
    let mut cmd = std::process::Command::new(path);
    if launch_valorant {
        cmd.args(["--launch-product=valorant", "--launch-patchline=live"]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("啟動 Riot Client 失敗: {e}"))
}

async fn query_rso_session_state(client: &mut RiotClient) -> Option<(String, bool)> {
    let lock = read_lockfile().ok()?;
    client.lockfile = Some(lock);
    let val = client.fetch_local_json("/rso-auth/v1/session").await.ok()?;
    let ty = val.get("type").and_then(Value::as_str)?.to_string();
    let persist = val
        .get("persistLogin")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some((ty, persist))
}

#[cfg(windows)]
mod win_input {
    use std::mem::size_of;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const VK_BACK: u16 = 0x08;
    const VK_TAB: u16 = 0x09;
    const VK_RETURN: u16 = 0x0D;
    const VK_CONTROL: u16 = 0x11;
    const SW_RESTORE: i32 = 9;
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const PW_RENDERFULLCONTENT: u32 = 3;
    const CLR_INVALID: u32 = 0xFFFF_FFFF;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MouseInput {
        pub dx: i32,
        pub dy: i32,
        pub mouse_data: u32,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct KeybdInput {
        pub w_vk: u16,
        pub w_scan: u16,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union InputUnion {
        pub mi: MouseInput,
        pub ki: KeybdInput,
        pub padding: [usize; 4],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Input {
        pub r#type: u32,
        pub u: InputUnion,
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(
            lp_enum_func: unsafe extern "system" fn(isize, isize) -> i32,
            l_param: isize,
        ) -> i32;
        fn IsWindowVisible(h_wnd: isize) -> i32;
        fn GetWindowTextW(h_wnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetClassNameW(h_wnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        fn GetClientRect(h_wnd: isize, lp_rect: *mut Rect) -> i32;
        fn ClientToScreen(h_wnd: isize, lp_point: *mut Point) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn ShowWindow(h_wnd: isize, n_cmd_show: i32) -> i32;
        fn SetWindowPos(
            h_wnd: isize,
            h_wnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn SetForegroundWindow(h_wnd: isize) -> i32;
        fn BringWindowToTop(h_wnd: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(h_wnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn GetDC(h_wnd: isize) -> isize;
        fn ReleaseDC(h_wnd: isize, h_dc: isize) -> i32;
        fn PrintWindow(h_wnd: isize, hdc_blt: isize, n_flags: u32) -> i32;
        fn OpenClipboard(h_wnd_new_owner: isize) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(u_format: u32, h_mem: isize) -> isize;
        fn CloseClipboard() -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
        fn SelectObject(hdc: isize, h: isize) -> isize;
        fn GetPixel(hdc: isize, x: i32, y: i32) -> u32;
        fn DeleteObject(ho: isize) -> i32;
        fn DeleteDC(hdc: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> isize;
        fn GlobalLock(h_mem: isize) -> *mut u8;
        fn GlobalUnlock(h_mem: isize) -> i32;
        fn GlobalFree(h_mem: isize) -> isize;
    }

    unsafe extern "system" fn find_riot_window_proc(hwnd: isize, lparam: isize) -> i32 {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title.contains("Riot Client") {
                let mut cls_buf = [0u16; 128];
                let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
                let cls_name = if cls_len > 0 {
                    String::from_utf16_lossy(&cls_buf[..cls_len as usize])
                } else {
                    String::new()
                };
                if cls_name != "Chrome_WidgetWin_1" {
                    return 1;
                }
                let mut r = Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetClientRect(hwnd, &mut r) != 0
                    && (r.right - r.left) >= 600
                    && (r.bottom - r.top) >= 400
                {
                    let target = &mut *(lparam as *mut isize);
                    *target = hwnd;
                    return 0;
                }
            }
        }
        1
    }

    pub fn find_riot_client_hwnd() -> Option<isize> {
        let mut found: isize = 0;
        unsafe {
            EnumWindows(find_riot_window_proc, (&mut found as *mut isize) as isize);
        }
        if found != 0 {
            Some(found)
        } else {
            None
        }
    }

    fn client_size(hwnd: isize) -> Option<(i32, i32)> {
        let mut r = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(hwnd, &mut r) } != 0 {
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
        None
    }

    fn sidebar_metrics(client_w: i32, client_h: i32) -> (f32, f32) {
        let sidebar_w = (client_w as f32 * 0.263).clamp(320.0, 460.0);
        (sidebar_w, client_h as f32)
    }

    fn rgb_from_colorref(c: u32) -> Option<(u8, u8, u8)> {
        if c == CLR_INVALID {
            return None;
        }
        Some(((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8))
    }

    fn is_login_form_painted(hwnd: isize) -> bool {
        let Some((cw, ch)) = client_size(hwnd) else {
            return false;
        };
        let (sidebar_w, client_h) = sidebar_metrics(cw, ch);
        let bg_x = (sidebar_w * 0.10).round() as i32;
        let bg_y = (client_h * 0.10).round() as i32;
        let box_x = (sidebar_w * 0.50).round() as i32;
        let box_y = (client_h * 0.300).round() as i32;

        unsafe {
            let wnd_dc = GetDC(hwnd);
            if wnd_dc == 0 {
                return false;
            }
            let mem_dc = CreateCompatibleDC(wnd_dc);
            let bmp = CreateCompatibleBitmap(wnd_dc, cw, ch);
            if mem_dc == 0 || bmp == 0 {
                if bmp != 0 {
                    DeleteObject(bmp);
                }
                if mem_dc != 0 {
                    DeleteDC(mem_dc);
                }
                ReleaseDC(hwnd, wnd_dc);
                return false;
            }

            let old = SelectObject(mem_dc, bmp);
            let mut painted = false;
            for flag in [PW_RENDERFULLCONTENT, 2] {
                if PrintWindow(hwnd, mem_dc, flag) != 0 {
                    let bg_c = rgb_from_colorref(GetPixel(mem_dc, bg_x, bg_y));
                    let box_c = rgb_from_colorref(GetPixel(mem_dc, box_x, box_y));
                    if let (Some((br, bg, bb)), Some((ur, ug, ub))) = (bg_c, box_c) {
                        if br >= 230
                            && bg >= 230
                            && bb >= 230
                            && ur >= 205
                            && ug >= 205
                            && ub >= 205
                        {
                            painted = true;
                            break;
                        }
                    }
                }
            }

            SelectObject(mem_dc, old);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            ReleaseDC(hwnd, wnd_dc);
            painted
        }
    }

    fn force_foreground(hwnd: isize) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );

            let fg = GetForegroundWindow();
            let cur_tid = GetCurrentThreadId();
            let fg_tid = if fg != 0 {
                GetWindowThreadProcessId(fg, ptr::null_mut())
            } else {
                0
            };
            let target_tid = GetWindowThreadProcessId(hwnd, ptr::null_mut());
            if fg_tid != 0 && fg_tid != cur_tid {
                let _ = AttachThreadInput(cur_tid, fg_tid, 1);
            }
            if target_tid != 0 && target_tid != cur_tid {
                let _ = AttachThreadInput(cur_tid, target_tid, 1);
            }
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            if target_tid != 0 && target_tid != cur_tid {
                let _ = AttachThreadInput(cur_tid, target_tid, 0);
            }
            if fg_tid != 0 && fg_tid != cur_tid {
                let _ = AttachThreadInput(cur_tid, fg_tid, 0);
            }
        }
    }

    fn click_client_pos(hwnd: isize, x: i32, y: i32) {
        let mut pt = Point { x, y };
        unsafe {
            if ClientToScreen(hwnd, &mut pt) == 0 {
                return;
            }
            let _ = SetCursorPos(pt.x, pt.y);
            thread::sleep(Duration::from_millis(55));
            let down = Input {
                r#type: INPUT_MOUSE,
                u: InputUnion {
                    mi: MouseInput {
                        dx: 0,
                        dy: 0,
                        mouse_data: 0,
                        dw_flags: MOUSEEVENTF_LEFTDOWN,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            };
            let up = Input {
                r#type: INPUT_MOUSE,
                u: InputUnion {
                    mi: MouseInput {
                        dx: 0,
                        dy: 0,
                        mouse_data: 0,
                        dw_flags: MOUSEEVENTF_LEFTUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            };
            let seq = [down, up];
            SendInput(seq.len() as u32, seq.as_ptr(), size_of::<Input>() as i32);
        }
    }

    fn key_event(vk: u16, flags: u32) -> Input {
        Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn send_vk(vk: u16) {
        let seq = [key_event(vk, 0), key_event(vk, KEYEVENTF_KEYUP)];
        unsafe {
            SendInput(seq.len() as u32, seq.as_ptr(), size_of::<Input>() as i32);
        }
    }

    fn send_ctrl_vk(vk: u16) {
        let seq = [
            key_event(VK_CONTROL, 0),
            key_event(vk, 0),
            key_event(vk, KEYEVENTF_KEYUP),
            key_event(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        unsafe {
            SendInput(seq.len() as u32, seq.as_ptr(), size_of::<Input>() as i32);
        }
    }

    fn select_all_and_clear() {
        send_ctrl_vk(0x41);
        thread::sleep(Duration::from_millis(45));
        send_vk(VK_BACK);
        thread::sleep(Duration::from_millis(45));
    }

    fn set_clipboard_unicode(text: &str) -> bool {
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = utf16.len() * 2;

        let mut opened = false;
        for _ in 0..6 {
            if unsafe { OpenClipboard(0) } != 0 {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        if !opened {
            return false;
        }

        let ok = unsafe {
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem == 0 {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                GlobalFree(hmem);
                CloseClipboard();
                return false;
            }
            ptr::copy_nonoverlapping(utf16.as_ptr() as *const u8, ptr, byte_len);
            GlobalUnlock(hmem);
            let res = SetClipboardData(CF_UNICODETEXT, hmem);
            if res == 0 {
                GlobalFree(hmem);
            }
            CloseClipboard();
            res != 0
        };
        ok
    }

    fn clear_clipboard() {
        for _ in 0..4 {
            if unsafe { OpenClipboard(0) } != 0 {
                unsafe {
                    let _ = EmptyClipboard();
                    let _ = CloseClipboard();
                }
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn send_unicode_str(text: &str, cancel: &AtomicBool) -> bool {
        for code in text.encode_utf16() {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            let down = Input {
                r#type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: code,
                        dw_flags: KEYEVENTF_UNICODE,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            };
            let up = Input {
                r#type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: code,
                        dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            };
            let seq = [down, up];
            unsafe {
                SendInput(seq.len() as u32, seq.as_ptr(), size_of::<Input>() as i32);
            }
            thread::sleep(Duration::from_millis(14));
        }
        true
    }

    fn paste_or_type(text: &str, cancel: &AtomicBool) -> bool {
        if set_clipboard_unicode(text) {
            thread::sleep(Duration::from_millis(45));
            send_ctrl_vk(0x56);
            thread::sleep(Duration::from_millis(110));
            true
        } else {
            send_unicode_str(text, cancel)
        }
    }

    pub fn autofill_riot_login(
        username: &str,
        password: &str,
        click_stay_signed_in: bool,
        cancel: &AtomicBool,
    ) -> Result<(isize, i32, i32), String> {
        // Re-query Chrome_WidgetWin_1 HWND every tick so recreated startup handles are never stale,
        // and fall back cleanly if a live window stays visible for ~7.2s without pixel match.
        let mut target: Option<isize> = None;
        let mut seen_hwnd_ticks: u32 = 0;

        for _ in 0..70 {
            if cancel.load(Ordering::Relaxed) {
                return Err("使用者已取消自動登入".into());
            }
            if let Some(h) = find_riot_client_hwnd() {
                target = Some(h);
                if is_login_form_painted(h) {
                    break;
                }
                seen_hwnd_ticks += 1;
                if seen_hwnd_ticks >= 18 {
                    break;
                }
            } else {
                target = None;
                seen_hwnd_ticks = 0;
            }
            thread::sleep(Duration::from_millis(400));
        }

        let Some(target) = target else {
            return Err("逾時未偵測到 Riot Client 登入視窗".into());
        };

        thread::sleep(Duration::from_millis(500));
        if cancel.load(Ordering::Relaxed) {
            return Err("使用者已取消自動登入".into());
        }

        let Some((cw, ch)) = client_size(target) else {
            return Err("無法取得 Riot Client 視窗尺寸".into());
        };
        let (sidebar_w, client_h) = sidebar_metrics(cw, ch);

        force_foreground(target);
        thread::sleep(Duration::from_millis(300));
        if cancel.load(Ordering::Relaxed) {
            return Err("使用者已取消自動登入".into());
        }

        // 1. Toggle "保持登入" beforehand so it never breaks keyboard focus between username and password
        if click_stay_signed_in {
            click_client_pos(
                target,
                (sidebar_w * 0.18).round() as i32,
                (client_h * 0.502).round() as i32,
            );
            thread::sleep(Duration::from_millis(150));
        }

        // 2. Click username input, clear any residue, paste username
        click_client_pos(
            target,
            (sidebar_w * 0.50).round() as i32,
            (client_h * 0.300).round() as i32,
        );
        thread::sleep(Duration::from_millis(180));
        select_all_and_clear();
        if !paste_or_type(username, cancel) {
            return Err("使用者已取消自動登入".into());
        }
        thread::sleep(Duration::from_millis(150));

        // 3. Press Tab into password input, clear, paste password, wipe clipboard immediately, submit
        send_vk(VK_TAB);
        thread::sleep(Duration::from_millis(180));
        select_all_and_clear();
        if !paste_or_type(password, cancel) {
            clear_clipboard();
            return Err("使用者已取消自動登入".into());
        }
        thread::sleep(Duration::from_millis(140));
        clear_clipboard();

        thread::sleep(Duration::from_millis(180));
        send_vk(VK_RETURN);

        Ok((target, cw, ch))
    }

    pub fn click_submit_arrow(hwnd: isize) {
        if let Some((cw, ch)) = client_size(hwnd) {
            let (sidebar_w, client_h) = sidebar_metrics(cw, ch);
            force_foreground(hwnd);
            thread::sleep(Duration::from_millis(120));
            click_client_pos(
                hwnd,
                (sidebar_w * 0.50).round() as i32,
                (client_h * 0.780).round() as i32,
            );
        }
    }

    #[cfg(test)]
    pub fn input_struct_size() -> usize {
        size_of::<Input>()
    }
}

#[cfg(not(windows))]
mod win_input {
    use std::sync::atomic::AtomicBool;
    pub fn autofill_riot_login(
        _u: &str,
        _p: &str,
        _stay: bool,
        _c: &AtomicBool,
    ) -> Result<(isize, i32, i32), String> {
        Err("僅支援 Windows 平台自動填入".into())
    }
    pub fn click_submit_arrow(_hwnd: isize) {}
}

#[cfg(all(test, windows, target_pointer_width = "64"))]
pub fn win32_input_struct_size() -> usize {
    win_input::input_struct_size()
}

fn push_log(progress: &Arc<Mutex<AutoLoginProgress>>, ctx: &egui::Context, line: &str) {
    let ts = Local::now().format("%H:%M:%S");
    if let Ok(mut g) = progress.lock() {
        g.logs.push(format!("[{ts}] {line}"));
        if g.logs.len() > 40 {
            let drop_n = g.logs.len() - 40;
            g.logs.drain(0..drop_n);
        }
    }
    ctx.request_repaint();
}

fn set_step(progress: &Arc<Mutex<AutoLoginProgress>>, ctx: &egui::Context, step: usize) {
    if let Ok(mut g) = progress.lock() {
        g.step_index = step;
    }
    ctx.request_repaint();
}

fn set_error(progress: &Arc<Mutex<AutoLoginProgress>>, ctx: &egui::Context, err: String) {
    let ts = Local::now().format("%H:%M:%S");
    if let Ok(mut g) = progress.lock() {
        g.logs.push(format!("[{ts}] 錯誤: {err}"));
        g.error = Some(err);
    }
    ctx.request_repaint();
}

pub fn spawn_auto_login(
    runtime: &Arc<Runtime>,
    account: AccountRecord,
    settings: AutoLoginSettings,
    progress: Arc<Mutex<AutoLoginProgress>>,
    cancel: Arc<AtomicBool>,
    resume_2fa: Arc<AtomicBool>,
    cmd_tx: mpsc::UnboundedSender<PollerCommand>,
    ctx: egui::Context,
) {
    cancel.store(false, Ordering::Relaxed);
    resume_2fa.store(false, Ordering::Relaxed);

    if let Ok(mut g) = progress.lock() {
        *g = AutoLoginProgress {
            active: true,
            account_id: account.id.clone(),
            alias: account.alias.clone(),
            riot_id: if account.riot_id.is_empty() {
                account.username.clone()
            } else {
                account.riot_id.clone()
            },
            rank_color: account.rank_color.clone(),
            theme: account.theme,
            step_index: 0,
            paused_2fa: false,
            done: false,
            error: None,
            logs: vec![format!(
                "[{}] 切換目標 -> {} ({})",
                Local::now().format("%H:%M:%S"),
                account.alias,
                match account.login_mode {
                    LoginMode::SessionFirst => "優先 Session 秒切",
                    LoginMode::AutofillOnly => "帳密自動填入",
                }
            )],
            captured_session_at: None,
        };
    }
    ctx.request_repaint();

    runtime.spawn(async move {
        // Step 0: Close running Riot / VALORANT processes
        set_step(&progress, &ctx, 0);
        if settings.kill_before_switch {
            tokio::task::spawn_blocking(kill_riot_processes).await.ok();
            tokio::time::sleep(Duration::from_millis(1000)).await;
            push_log(&progress, &ctx, "已關閉執行中的 Riot Client / VALORANT");
        } else {
            push_log(&progress, &ctx, "依設定略過關閉既有程序");
        }

        if cancel.load(Ordering::Relaxed) {
            return;
        }

        // Step 1: Decrypt DPAPI password and restore or clear Session
        set_step(&progress, &ctx, 1);
        let password = match unprotect_string_b64(&account.password_dpapi_b64) {
            Ok(pw) => pw,
            Err(e) => {
                set_error(&progress, &ctx, e);
                return;
            }
        };

        let mut using_session = false;
        if account.login_mode == LoginMode::SessionFirst {
            match restore_session_snapshot(&account.id) {
                Ok(true) => {
                    using_session = true;
                    push_log(&progress, &ctx, "已還原加密 Session 快照至 Riot 設定檔");
                }
                Ok(false) => {
                    clear_riot_private_settings();
                    push_log(&progress, &ctx, "無本機 Session 快照，改走帳密自動填入");
                }
                Err(e) => {
                    clear_riot_private_settings();
                    push_log(&progress, &ctx, &format!("還原 Session 失敗，退回帳密填入 ({e})"));
                }
            }
        } else {
            clear_riot_private_settings();
            push_log(&progress, &ctx, "已清理舊 Session，準備重新填入帳密");
        }

        if cancel.load(Ordering::Relaxed) {
            return;
        }

        // Step 2: Launch Riot Client
        set_step(&progress, &ctx, 2);
        let rc_path = settings.riot_client_path.clone();
        let launch_val = settings.launch_valorant;
        if let Err(e) = tokio::task::spawn_blocking(move || spawn_riot_client(&rc_path, launch_val))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r)
        {
            set_error(&progress, &ctx, e);
            return;
        }
        push_log(
            &progress,
            &ctx,
            if launch_val {
                "已啟動 RiotClientServices.exe (--launch-product=valorant)"
            } else {
                "已啟動 RiotClientServices.exe（僅客戶端模式）"
            },
        );

        if cancel.load(Ordering::Relaxed) {
            return;
        }

        // Step 3: Wait for RSO /rso-auth/v1/session readiness before filling or verifying
        set_step(&progress, &ctx, 3);
        let mut rso_client = RiotClient::new();
        let mut rso_type: Option<String> = None;
        let mut persist_login = false;

        for _ in 0..60 {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Some((ty, persist)) = query_rso_session_state(&mut rso_client).await {
                persist_login = persist;
                if ty == "authenticated" || ty == "needs_credentials" || ty == "multifactor" {
                    rso_type = Some(ty);
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        if cancel.load(Ordering::Relaxed) {
            return;
        }

        let mut authed = rso_type.as_deref() == Some("authenticated");

        if authed {
            push_log(&progress, &ctx, "Session 權杖自動登入成功");
        } else if !using_session || settings.fallback_autofill {
            if using_session {
                push_log(&progress, &ctx, "Session 快照已失效，自動改為填入帳號密碼");
            }
            if password.trim().is_empty() {
                set_error(
                    &progress,
                    &ctx,
                    "該帳號未儲存密碼，請先編輯並輸入密碼或擷取有效 Session".into(),
                );
                return;
            }

            push_log(&progress, &ctx, "正在等待 Riot Client 登入畫面繪製完成...");

            let uname = account.username.clone();
            let pw = password.clone();
            let want_persist = account.login_mode == LoginMode::SessionFirst && !persist_login;
            let cancel_clone = cancel.clone();
            let fill_res = tokio::task::spawn_blocking(move || {
                win_input::autofill_riot_login(&uname, &pw, want_persist, &cancel_clone)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);

            let (hwnd, cw, ch) = match fill_res {
                Ok(info) => info,
                Err(e) => {
                    set_error(&progress, &ctx, e);
                    return;
                }
            };
            push_log(
                &progress,
                &ctx,
                &format!("已偵測登入畫面 ({cw}x{ch})，完成帳密自動填入"),
            );

            tokio::time::sleep(Duration::from_millis(700)).await;
            if let Some((ty, _)) = query_rso_session_state(&mut rso_client).await {
                if ty == "needs_credentials" {
                    tokio::task::spawn_blocking(move || win_input::click_submit_arrow(hwnd))
                        .await
                        .ok();
                    push_log(&progress, &ctx, "已補點登入送出箭頭");
                }
            }

            // Poll exact RSO auth state for 2FA / authenticated
            let mut ready_client = RiotClient::new();
            let mut logged_2fa = false;
            for _ in 0..45 {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                if let Some((ty, _)) = query_rso_session_state(&mut rso_client).await {
                    if ty == "authenticated" {
                        authed = true;
                        break;
                    }
                    if ty == "multifactor" && !logged_2fa {
                        logged_2fa = true;
                        if let Ok(mut g) = progress.lock() {
                            g.paused_2fa = true;
                        }
                        push_log(
                            &progress,
                            &ctx,
                            "偵測到 Riot 雙重驗證 (2FA)，請於 Riot Client 輸入驗證碼",
                        );
                    }
                }
                if ready_client.ensure_ready().await.is_ok() {
                    authed = true;
                    break;
                }
                if let Ok(g) = progress.lock() {
                    if g.paused_2fa && resume_2fa.load(Ordering::Relaxed) {
                        drop(g);
                        if let Ok(mut g2) = progress.lock() {
                            g2.paused_2fa = false;
                        }
                        push_log(&progress, &ctx, "使用者已確認完成 2FA，繼續等待登入就緒");
                    }
                }
                tokio::time::sleep(Duration::from_millis(1000)).await;
            }
        }

        if cancel.load(Ordering::Relaxed) {
            return;
        }

        // Automatically capture Session snapshot after first credential login so future switches skip password entry
        if authed
            && account.login_mode == LoginMode::SessionFirst
            && (!using_session || account.session_saved_at.is_none())
        {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            match capture_current_session(&account.id) {
                Ok(ts) => {
                    if let Ok(mut g) = progress.lock() {
                        g.captured_session_at = Some(ts);
                    }
                    push_log(
                        &progress,
                        &ctx,
                        "已自動擷取本次 Session 快照，下次將直接秒切",
                    );
                }
                Err(e) => {
                    push_log(&progress, &ctx, &format!("自動擷取 Session 略過 ({e})"));
                }
            }
        }

        // Step 4: Sync HUD
        set_step(&progress, &ctx, 4);
        let _ = cmd_tx.send(PollerCommand::Refresh);
        push_log(&progress, &ctx, "已送出 HUD 狀態重新整理指令");

        if let Ok(mut g) = progress.lock() {
            g.paused_2fa = false;
            g.done = true;
            g.step_index = 4;
        }
        ctx.request_repaint();
    });
}

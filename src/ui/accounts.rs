use crate::accounts::autologin::{is_riot_client_running, AutoLoginProgress, AUTO_LOGIN_STEPS};
use crate::accounts::dpapi::unprotect_string_b64;
use crate::accounts::store::{
    format_rank_label, AccountRecord, AccountTheme, AccountVault, LoginMode,
};
use crate::models::{LoggedInProfile, MatchSnapshot};
use crate::ui::icons::{
    draw_close, draw_gear, draw_more_horiz, draw_play, draw_plus, draw_rank_hex,
};
use crate::ui::scoreboard::{span, text};
use crate::ui::textures::TextureCache;
use crate::ui::theme::{
    glass_panel_fill, glass_shadow, paint_hairline, parse_hex_color, ACCENT_RED, ALLY_COLOR,
    DANGER_COLOR, GLASS_BORDER, GLASS_BORDER_STRONG, SELF_COLOR, SUCCESS_COLOR, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, WARNING_COLOR,
};
use egui::{
    pos2, vec2, Align, Color32, CursorIcon, Frame, Layout, Rect, RichText, Rounding, Shape, Stroke,
    Vec2,
};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct AccountFormState {
    pub editing_id: Option<String>,
    pub alias: String,
    pub riot_id: String,
    pub username: String,
    pub password: String,
    pub show_password: bool,
    pub region: String,
    pub group: String,
    pub login_mode: LoginMode,
    pub theme: AccountTheme,
    pub is_default: bool,
    pub error: Option<String>,
}

impl AccountFormState {
    pub fn new_empty() -> Self {
        Self {
            editing_id: None,
            alias: String::new(),
            riot_id: String::new(),
            username: String::new(),
            password: String::new(),
            show_password: false,
            region: "AP".to_string(),
            group: "小號".to_string(),
            login_mode: LoginMode::SessionFirst,
            theme: AccountTheme::Crimson,
            is_default: false,
            error: None,
        }
    }

    pub fn from_record(acc: &AccountRecord) -> Self {
        let password = if acc.password_dpapi_b64.is_empty() {
            String::new()
        } else {
            unprotect_string_b64(&acc.password_dpapi_b64).unwrap_or_default()
        };
        Self {
            editing_id: Some(acc.id.clone()),
            alias: acc.alias.clone(),
            riot_id: acc.riot_id.clone(),
            username: acc.username.clone(),
            password,
            show_password: false,
            region: acc.region.clone(),
            group: acc.group.clone(),
            login_mode: acc.login_mode,
            theme: acc.theme,
            is_default: acc.is_default,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum AccountsDrawer {
    Closed,
    AccountForm(AccountFormState),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccountSort {
    Original,
    Recent,
    Name,
}

impl AccountSort {
    fn label(self) -> &'static str {
        match self {
            Self::Original => "原始順序",
            Self::Recent => "最近使用",
            Self::Name => "帳號名稱",
        }
    }
}

fn visible_accounts<'a>(
    accounts: &'a [AccountRecord],
    state: &AccountsUiState,
) -> Vec<&'a AccountRecord> {
    let query = state.search_query.trim().to_lowercase();
    let mut filtered: Vec<_> = accounts
        .iter()
        .filter(|a| {
            (state.filter_group == "all" || a.group == state.filter_group)
                && (query.is_empty()
                    || [&a.alias, &a.riot_id, &a.username, &a.region, &a.group]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&query)))
        })
        .collect();
    match state.sort {
        AccountSort::Original => {}
        AccountSort::Recent => filtered.sort_by_key(|a| std::cmp::Reverse(a.last_used_at)),
        AccountSort::Name => filtered.sort_by_cached_key(|a| a.alias.to_lowercase()),
    }
    filtered
}

fn removal_dialog(
    ctx: &egui::Context,
    state: &mut AccountsUiState,
    vault: &AccountVault,
) -> AccountsAction {
    let Some(id) = state.pending_removal.as_deref() else {
        return AccountsAction::None;
    };
    let Some(account) = vault.accounts.iter().find(|a| a.id == id) else {
        state.pending_removal = None;
        return AccountsAction::None;
    };
    let response = egui::Modal::new(egui::Id::new("confirm_account_removal"))
        .backdrop_color(Color32::from_black_alpha(172))
        .frame(Frame::window(&ctx.style()).inner_margin(22.0))
        .show(ctx, |ui| {
            ui.set_width(350.0);
            ui.label(
                RichText::new("從這台電腦移除帳號？")
                    .color(TEXT_PRIMARY)
                    .strong()
                    .size(17.0),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(&account.alias).color(SELF_COLOR).size(15.0));
            if !account.riot_id.is_empty() {
                ui.label(RichText::new(&account.riot_id).color(TEXT_SECONDARY));
            }
            ui.label(
                "將清除這個帳號在 VRC 儲存的登入資料與快照。此動作無法復原，Riot 帳號本身會保留。",
            );
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let remove = ui
                    .add(
                        egui::Button::new(RichText::new("確認移除").color(Color32::WHITE))
                            .fill(Color32::from_rgb(193, 39, 58))
                            .min_size(vec2(96.0, 32.0)),
                    )
                    .clicked();
                let cancel = ui
                    .add_sized([72.0, 32.0], egui::Button::new("取消"))
                    .clicked();
                (remove, cancel)
            })
            .inner
        });
    let (confirm, cancel) = response.inner;
    if cancel || response.should_close() {
        state.pending_removal = None;
    } else if confirm {
        state.pending_removal = None;
        state.drawer = AccountsDrawer::Closed;
        return AccountsAction::DeleteAccount(account.id.clone());
    }
    AccountsAction::None
}

pub fn parse_shared_account_clipboard(text: &str) -> Option<AccountFormState> {
    let mut username = String::new();
    let mut password = String::new();
    let mut riot_id = String::new();
    let mut region = String::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once(':').or_else(|| line.split_once('：')) else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = raw_val.trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "帳號" | "account" | "username" | "user" => username = val.to_string(),
            "密碼" | "password" | "pass" => password = val.to_string(),
            "riot id" | "riotid" => riot_id = val.to_string(),
            "區服" | "region" => {
                let upper = val.to_ascii_uppercase();
                if matches!(upper.as_str(), "AP" | "KR" | "NA" | "EU") {
                    region = upper;
                }
            }
            _ => {}
        }
    }

    if username.is_empty() || password.is_empty() {
        return None;
    }

    let alias = if !riot_id.is_empty() {
        riot_id.split('#').next().unwrap_or(&riot_id).trim().to_string()
    } else {
        username.clone()
    };

    let mut form = AccountFormState::new_empty();
    form.alias = alias;
    form.riot_id = riot_id;
    form.username = username;
    form.password = password;
    if !region.is_empty() {
        form.region = region;
    }
    Some(form)
}

#[cfg(windows)]
fn read_clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd_new_owner: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(hmem: isize) -> *mut u8;
        fn GlobalUnlock(hmem: isize) -> i32;
    }

    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle == 0 {
            CloseClipboard();
            return None;
        }
        let ptr = GlobalLock(handle) as *const u16;
        if ptr.is_null() {
            CloseClipboard();
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        GlobalUnlock(handle);
        CloseClipboard();
        Some(text)
    }
}

#[cfg(not(windows))]
fn read_clipboard_text() -> Option<String> {
    None
}

fn clipboard_import_dialog(ctx: &egui::Context, state: &mut AccountsUiState) {
    let Some(parsed) = state.pending_clipboard_import.clone() else {
        return;
    };
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("acc_clip_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(6, 6, 8, 175));
        });

    let mut open = true;
    let response = egui::Window::new("偵測到剪貼簿帳號資訊")
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .default_width(360.0)
        .frame(
            Frame::none()
                .fill(Color32::from_rgb(28, 28, 32))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
                .rounding(Rounding::same(12.0))
                .shadow(glass_shadow())
                .inner_margin(vec2(18.0, 16.0)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new("剪貼簿中有標準格式的帳號密碼，是否自動帶入表單？")
                    .color(TEXT_PRIMARY),
            );
            Frame::none()
                .fill(Color32::from_rgb(20, 20, 24))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                .rounding(Rounding::same(8.0))
                .inner_margin(vec2(10.0, 8.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("帳號: {}", parsed.username))
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new("密碼: 已包含")
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                    if !parsed.riot_id.is_empty() {
                        ui.label(
                            RichText::new(format!("Riot ID: {}", parsed.riot_id))
                                .size(12.0)
                                .color(TEXT_SECONDARY),
                        );
                    }
                    ui.label(
                        RichText::new(format!("區服: {}", parsed.region))
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                });
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let apply = ui
                    .add(
                        egui::Button::new(RichText::new("自動帶入").color(Color32::WHITE))
                            .fill(ACCENT_RED)
                            .min_size(vec2(96.0, 32.0)),
                    )
                    .clicked();
                let cancel = ui
                    .add_sized([72.0, 32.0], egui::Button::new("取消"))
                    .clicked();
                (apply, cancel)
            })
            .inner
        });

    let (apply, cancel) = response
        .as_ref()
        .and_then(|r| r.inner)
        .unwrap_or((false, false));
    let should_close = !open;
    if apply {
        state.drawer = AccountsDrawer::AccountForm(parsed);
        state.pending_clipboard_import = None;
        state.push_toast("已從剪貼簿自動帶入帳號資訊");
    } else if cancel || should_close {
        state.pending_clipboard_import = None;
    }
}

pub struct AccountsUiState {
    sort: AccountSort,
    pending_removal: Option<String>,
    pending_clipboard_import: Option<AccountFormState>,
    pub filter_group: String,
    pub search_query: String,
    pub open_menu_id: Option<String>,
    pub menu_anchor: egui::Pos2,
    pub drawer: AccountsDrawer,
    pub toast: Option<(String, Instant)>,
}

impl Default for AccountsUiState {
    fn default() -> Self {
        Self {
            sort: AccountSort::Original,
            pending_removal: None,
            pending_clipboard_import: None,
            filter_group: "all".to_string(),
            search_query: String::new(),
            open_menu_id: None,
            menu_anchor: pos2(0.0, 0.0),
            drawer: AccountsDrawer::Closed,
            toast: None,
        }
    }
}

impl AccountsUiState {
    pub fn push_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }
}

pub enum AccountsAction {
    None,
    LaunchAccount(String),
    CancelLaunch,
    Resume2FA,
    CloseLaunchOverlay,
    CaptureCurrentSession,
    BindCurrentProfile(String),
    SaveAccount(AccountFormState),
    DeleteAccount(String),
    SetDefaultAccount(String),
    CopyAccountInfo(String),
    SaveSettings,
}

struct ThemeColors {
    top_left: Color32,
    accent: Color32,
}

fn theme_palette(theme: AccountTheme) -> ThemeColors {
    match theme {
        AccountTheme::Emerald => ThemeColors {
            top_left: Color32::from_rgb(13, 38, 34),
            accent: Color32::from_rgb(45, 212, 143),
        },
        AccountTheme::Violet => ThemeColors {
            top_left: Color32::from_rgb(30, 20, 51),
            accent: Color32::from_rgb(192, 132, 252),
        },
        AccountTheme::Amber => ThemeColors {
            top_left: Color32::from_rgb(43, 31, 15),
            accent: Color32::from_rgb(251, 191, 36),
        },
        AccountTheme::Crimson => ThemeColors {
            top_left: Color32::from_rgb(42, 18, 25),
            accent: Color32::from_rgb(255, 70, 85),
        },
        AccountTheme::Slate => ThemeColors {
            top_left: Color32::from_rgb(22, 30, 46),
            accent: Color32::from_rgb(148, 163, 184),
        },
    }
}

fn current_logged_in_profile(snapshot: &MatchSnapshot) -> Option<&LoggedInProfile> {
    snapshot
        .logged_in_profile
        .as_ref()
        .filter(|p| !p.riot_id.is_empty() && !p.riot_id.eq_ignore_ascii_case("Player"))
}

fn is_profile_matched(acc: &AccountRecord, profile: &LoggedInProfile) -> bool {
    if !profile.puuid.is_empty() {
        if let Some(ref acc_puuid) = acc.puuid {
            if acc_puuid.eq_ignore_ascii_case(&profile.puuid) {
                return true;
            }
        }
    }
    !acc.riot_id.is_empty() && acc.riot_id.eq_ignore_ascii_case(&profile.riot_id)
}

pub fn render_accounts_tab(
    ui: &mut egui::Ui,
    vault: &mut AccountVault,
    snapshot: &MatchSnapshot,
    state: &mut AccountsUiState,
    progress: &AutoLoginProgress,
    textures: &mut TextureCache,
    opacity: f32,
) -> AccountsAction {
    let ctx = &ui.ctx().clone();
    let mut action = AccountsAction::None;

    if state.pending_removal.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if state.open_menu_id.is_some() {
            state.open_menu_id = None;
        } else if !matches!(state.drawer, AccountsDrawer::Closed) {
            state.drawer = AccountsDrawer::Closed;
        }
    }

    let current_profile = current_logged_in_profile(snapshot);

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("帳號管理")
                .size(19.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(8.0);
        if let Some(profile) = current_profile {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, SUCCESS_COLOR);
            ui.label(RichText::new("已登入").size(12.5).color(TEXT_SECONDARY));
            ui.add(
                egui::Label::new(
                    RichText::new(&profile.riot_id)
                        .size(13.0)
                        .color(TEXT_PRIMARY),
                )
                .truncate(),
            );
            ui.label(
                RichText::new(format_rank_label(&profile.rank))
                    .size(12.0)
                    .color(parse_hex_color(&profile.rank.color)),
            );
        } else {
            ui.label(RichText::new("尚未登入遊戲").size(12.5).color(TEXT_MUTED));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_outline_btn(
                ui,
                "btn_autologin_settings",
                "自動登入設定",
                opacity,
                |p, c, col| draw_gear(p, c, 14.0, col),
            ) {
                state.open_menu_id = None;
                state.drawer = AccountsDrawer::Settings;
            }
            if compact_outline_btn(ui, "btn_capture_session", "儲存登入快照", opacity) {
                action = AccountsAction::CaptureCurrentSession;
            }
        });
    });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (key, label) in [("all", "全部"), ("本帳", "本帳"), ("小號", "小號")] {
            let selected = state.filter_group == key;
            let color = if selected {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            };
            let bg = if selected {
                Color32::from_rgb(59, 56, 80)
            } else {
                Color32::TRANSPARENT
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(label).size(13.0).color(color))
                        .fill(bg)
                        .stroke(Stroke::NONE)
                        .rounding(5.0),
                )
                .clicked()
            {
                state.filter_group = key.into();
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            egui::ComboBox::from_id_salt("accounts_sort")
                .width(112.0)
                .selected_text(state.sort.label())
                .show_ui(ui, |ui| {
                    for order in [
                        AccountSort::Original,
                        AccountSort::Recent,
                        AccountSort::Name,
                    ] {
                        ui.selectable_value(&mut state.sort, order, order.label());
                    }
                });
            ui.add_sized(
                vec2(222.0, 30.0),
                egui::TextEdit::singleline(&mut state.search_query)
                    .id_salt("account_search")
                    .hint_text("搜尋帳號或 Riot ID…")
                    .margin(vec2(10.0, 6.0)),
            );
        });
    });
    ui.add_space(6.0);

    let filtered = visible_accounts(&vault.accounts, state);
    if filtered.is_empty() && !vault.accounts.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("沒有符合的帳號").color(TEXT_SECONDARY));
            if ui.button("清除篩選").clicked() {
                state.search_query.clear();
                state.filter_group = "all".into();
            }
        });
    }

    let avail_w = ui.available_width();
    let cols = if avail_w >= 930.0 {
        3
    } else if avail_w >= 540.0 {
        2
    } else {
        1
    };
    let gap = 14.0;
    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).max(240.0);
    let card_h = 226.0;

    let total_slots = filtered.len() + 1;
    let rows = total_slots.div_ceil(cols);

    for row_idx in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for col_idx in 0..cols {
                let idx = row_idx * cols + col_idx;
                if idx < filtered.len() {
                    let acc = filtered[idx];
                    let is_active = current_profile
                        .map(|p| is_profile_matched(acc, p))
                        .unwrap_or(false);
                    if let Some(card_act) = render_profile_card(
                        ui,
                        ctx,
                        acc,
                        is_active,
                        card_w,
                        card_h,
                        state,
                        textures,
                    ) {
                        action = card_act;
                    }
                } else if idx == filtered.len() {
                    if render_add_account_card(ui, card_w, card_h) {
                        state.open_menu_id = None;
                        state.drawer = AccountsDrawer::AccountForm(AccountFormState::new_empty());
                        state.pending_clipboard_import =
                            read_clipboard_text().and_then(|t| parse_shared_account_clipboard(&t));
                    }
                } else {
                    ui.allocate_exact_size(vec2(card_w, card_h), egui::Sense::hover());
                }
            }
        });
        ui.add_space(gap);
    }

    // 3. Minimal Bottom Status Strip
    ui.add_space(4.0);
    paint_hairline(ui);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let rc_running = is_riot_client_running();
        let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
        ui.painter().circle_filled(
            dot_r.center(),
            3.5,
            if rc_running {
                SUCCESS_COLOR
            } else {
                TEXT_MUTED
            },
        );
        ui.label(
            RichText::new(if rc_running {
                "Riot Client 執行中"
            } else {
                "Riot Client 未啟動"
            })
            .size(11.5)
            .color(TEXT_SECONDARY),
        );
        ui.label(RichText::new("·").size(11.5).color(TEXT_MUTED));
        ui.label(
            RichText::new("密碼透過本機加密儲存")
                .size(11.5)
                .color(TEXT_MUTED),
        );
    });

    // Context Dropdown Menu (`...` button on card)
    if let Some(ref menu_id) = state.open_menu_id.clone() {
        if let Some(acc) = vault.accounts.iter().find(|a| &a.id == menu_id).cloned() {
            let is_active = current_profile
                .map(|p| is_profile_matched(&acc, p))
                .unwrap_or(false);
            if let Some(menu_act) = render_card_context_menu(
                ctx,
                &acc,
                state,
                current_profile.is_some() && !is_active,
            ) {
                action = menu_act;
            }
        } else {
            state.open_menu_id = None;
        }
    }

    // Right Slide-Over Drawer (Account Form or Auto-Login Settings)
    if !matches!(state.drawer, AccountsDrawer::Closed) {
        if let Some(drawer_act) = render_right_drawer(ctx, vault, state, opacity) {
            action = drawer_act;
        }
    }

    if state.pending_removal.is_some() {
        return removal_dialog(ctx, state, vault);
    }

    if state.pending_clipboard_import.is_some() {
        clipboard_import_dialog(ctx, state);
    }

    // Focused Launch Execution Overlay
    if progress.active {
        if let Some(launch_act) = render_launch_overlay(ctx, progress) {
            action = launch_act;
        }
    }

    // Quiet Bottom-Right Toast
    if let Some((msg, at)) = state.toast.clone() {
        if at.elapsed() < Duration::from_secs(3) {
            render_toast(ctx, &msg);
        } else {
            state.toast = None;
        }
    }

    action
}

pub fn cover_uv_rect(tex_size: Vec2, dst_size: Vec2) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || dst_size.x <= 0.0 || dst_size.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let dst_aspect = dst_size.x / dst_size.y;
    if tex_aspect > dst_aspect {
        let visible_u = (dst_aspect / tex_aspect).clamp(0.05, 1.0);
        let pad_u = (1.0 - visible_u) * 0.5;
        Rect::from_min_max(pos2(pad_u, 0.0), pos2(1.0 - pad_u, 1.0))
    } else {
        let visible_v = (tex_aspect / dst_aspect).clamp(0.05, 1.0);
        let top_v = ((1.0 - visible_v) * 0.35).clamp(0.0, 1.0 - visible_v);
        Rect::from_min_max(pos2(0.0, top_v), pos2(1.0, top_v + visible_v))
    }
}

#[allow(clippy::too_many_arguments)]
fn render_profile_card(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    acc: &AccountRecord,
    is_active: bool,
    width: f32,
    height: f32,
    state: &mut AccountsUiState,
    textures: &mut TextureCache,
) -> Option<AccountsAction> {
    let mut act = None;
    let border_col = if is_active {
        Color32::from_rgba_unmultiplied(45, 212, 143, 125)
    } else {
        GLASS_BORDER
    };

    let (card_rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    ui.painter().rect_filled(
        card_rect,
        Rounding::same(11.0),
        Color32::from_rgba_unmultiplied(30, 30, 34, 242),
    );

    // Top Tactical Banner (88px)
    let banner_h = 88.0;
    let banner_rect = Rect::from_min_size(card_rect.min, vec2(width, banner_h));
    let pal = theme_palette(acc.theme);

    let banner_round = Rounding {
        nw: 11.0,
        ne: 11.0,
        sw: 0.0,
        se: 0.0,
    };
    ui.painter()
        .rect_filled(banner_rect, banner_round, pal.top_left);

    // Optional fetched wide Player Card art with aspect-preserving cover crop
    let mut drew_image = false;
    if let Some(ref url) = acc.player_card_url {
        let banner_url = url
            .replace("/largeart.png", "/wideart.png")
            .replace("/displayicon.png", "/wideart.png");
        if let Some(tex) = textures.get_or_fetch(ctx, &banner_url) {
            let uv = cover_uv_rect(tex.size_vec2(), banner_rect.size());
            let mut img_shape = egui::epaint::RectShape::filled(
                banner_rect,
                banner_round,
                Color32::from_rgba_unmultiplied(255, 255, 255, 220),
            );
            img_shape.fill_texture_id = tex.id();
            img_shape.uv = uv;
            ui.painter().add(img_shape);
            ui.painter().rect_filled(
                banner_rect,
                banner_round,
                Color32::from_rgba_unmultiplied(12, 12, 15, 72),
            );
            drew_image = true;
        }
    }
    if !drew_image {
        let diag = vec![
            pos2(banner_rect.right() - 125.0, banner_rect.top()),
            pos2(banner_rect.right(), banner_rect.top()),
            pos2(banner_rect.right(), banner_rect.bottom()),
            pos2(banner_rect.right() - 75.0, banner_rect.bottom()),
        ];
        ui.painter().add(Shape::convex_polygon(
            diag,
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 26),
            Stroke::NONE,
        ));
        ui.painter().circle_stroke(
            pos2(banner_rect.right() - 45.0, banner_rect.top() + 30.0),
            28.0,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 48),
            ),
        );
    }

    // Darken the bottom of the artwork for the status label.
    let scrim_rect = Rect::from_min_max(
        pos2(banner_rect.left(), banner_rect.bottom() - 40.0),
        banner_rect.right_bottom(),
    );
    ui.painter().rect_filled(
        scrim_rect,
        Rounding::ZERO,
        Color32::from_rgba_unmultiplied(30, 30, 34, 165),
    );

    // Banner Overlay UI (isolated child so parent horizontal row height stays exact)
    let inner_banner = banner_rect.shrink2(vec2(12.0, 9.0));
    let mut banner_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("acc_banner", &acc.id))
            .max_rect(inner_banner),
    );
    banner_ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 145))
                .stroke(Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 32),
                ))
                .rounding(Rounding::same(5.0))
                .inner_margin(vec2(7.0, 3.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{} · {}", acc.region, acc.group))
                            .size(10.5)
                            .color(TEXT_PRIMARY),
                    );
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (m_rect, m_resp) =
                    ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
                let m_resp = m_resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("帳號管理選項");
                ui.painter().rect_filled(
                    m_rect,
                    Rounding::same(6.0),
                    if m_resp.hovered() {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 195)
                    } else {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 135)
                    },
                );
                ui.painter().rect_stroke(
                    m_rect,
                    Rounding::same(6.0),
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 32)),
                );
                draw_more_horiz(
                    ui.painter(),
                    m_rect.center(),
                    14.0,
                    if m_resp.hovered() {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                );
                if m_resp.clicked() {
                    if state.open_menu_id.as_deref() == Some(&acc.id) {
                        state.open_menu_id = None;
                    } else {
                        state.open_menu_id = Some(acc.id.clone());
                        state.menu_anchor = pos2(m_rect.right() - 150.0, m_rect.bottom() + 6.0);
                    }
                }
            });
        });

        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let rank_col = parse_hex_color(&acc.rank_color);
            let (badge_rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::hover());
            ui.painter().rect_filled(
                badge_rect,
                Rounding::same(8.0),
                Color32::from_rgba_unmultiplied(20, 20, 24, 228),
            );
            ui.painter().rect_stroke(
                badge_rect,
                Rounding::same(8.0),
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(rank_col.r(), rank_col.g(), rank_col.b(), 100),
                ),
            );
            draw_rank_hex(ui.painter(), badge_rect.center(), 22.0, rank_col);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !is_active && acc.is_default {
                    status_tag(ui, "啟動預設", ALLY_COLOR);
                }
            });
        });
    });

    // Card Body strictly positioned below banner inside card_rect
    let body_rect = Rect::from_min_max(
        pos2(card_rect.left(), banner_rect.bottom()),
        card_rect.right_bottom(),
    )
    .shrink2(vec2(14.0, 12.0));

    let mut body_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("acc_body", &acc.id))
            .max_rect(body_rect),
    );
    body_ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.set_width(body_rect.width());

        let width = body_rect.width();
        let left = width * 0.54;
        let right = width - left - 6.0;
        let (head, _) = ui.allocate_exact_size(vec2(width, 21.0), egui::Sense::hover());
        let rank = pos2(head.right() - right, head.top());
        let rank_color = parse_hex_color(&acc.rank_color).lerp_to_gamma(TEXT_PRIMARY, 0.2);
        text(
            ui.painter(),
            span(head, head.left(), left),
            Align::Min,
            &acc.alias,
            15.5,
            TEXT_PRIMARY,
        );
        text(
            ui.painter(),
            span(head, rank.x, right),
            Align::Max,
            &acc.rank_label,
            12.0,
            rank_color,
        );
        let (row, info) = ui.allocate_exact_size(vec2(width, 18.0), egui::Sense::hover());
        let id_label = if acc.riot_id.is_empty() {
            "尚未綁定 Riot ID"
        } else {
            &acc.riot_id
        };
        let id_w = if is_active {
            (width - 52.0).max(80.0)
        } else {
            width
        };
        text(
            ui.painter(),
            span(row, row.left(), id_w),
            Align::Min,
            id_label,
            12.0,
            TEXT_SECONDARY,
        );
        info.on_hover_text(format!(
            "{}  ·  {}  ·  {}",
            acc.alias, id_label, acc.rank_label
        ));
        if is_active {
            text(
                ui.painter(),
                span(row, row.right() - 48.0, 48.0),
                Align::Max,
                "登入中",
                11.5,
                SUCCESS_COLOR,
            );
        }
        let last_used = acc
            .last_used_at
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
            .map(|date| {
                date.with_timezone(&chrono::Local)
                    .format("%Y/%m/%d  %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "尚無紀錄".to_owned());
        let (last, _) = ui.allocate_exact_size(vec2(width, 17.0), egui::Sense::hover());
        text(
            ui.painter(),
            last,
            Align::Min,
            format!("最近使用   {last_used}"),
            11.5,
            TEXT_MUTED,
        );
        ui.add_space(6.0);

        // Full-card-width Launch CTA
        let btn_w = body_rect.width();
        let (btn_rect, btn_resp) = ui.allocate_exact_size(vec2(btn_w, 34.0), egui::Sense::click());
        let btn_resp = btn_resp.on_hover_cursor(CursorIcon::PointingHand);
        let (btn_bg, btn_border, btn_fg) = if is_active {
            (
                if btn_resp.hovered() {
                    Color32::from_rgb(52, 50, 66)
                } else {
                    Color32::from_rgb(36, 36, 42)
                },
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(45, 212, 143, 80)),
                TEXT_PRIMARY,
            )
        } else if btn_resp.hovered() {
            (ACCENT_RED, Stroke::new(1.0_f32, ACCENT_RED), Color32::WHITE)
        } else {
            (
                Color32::from_rgb(42, 42, 49),
                Stroke::new(1.0_f32, GLASS_BORDER),
                TEXT_PRIMARY,
            )
        };
        ui.painter()
            .rect_filled(btn_rect, Rounding::same(8.0), btn_bg);
        ui.painter()
            .rect_stroke(btn_rect, Rounding::same(8.0), btn_border);

        let label = if is_active {
            "重新啟動 / 驗證"
        } else {
            "切換並啟動"
        };
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(12.5),
            btn_fg,
        );
        let total_w = 13.0 + 6.0 + galley.size().x;
        let start_x = btn_rect.center().x - total_w * 0.5;
        draw_play(
            ui.painter(),
            pos2(start_x + 6.0, btn_rect.center().y),
            12.0,
            btn_fg,
        );
        ui.painter().galley(
            pos2(start_x + 19.0, btn_rect.center().y - galley.size().y * 0.5),
            galley,
            btn_fg,
        );

        if btn_resp.clicked() {
            state.open_menu_id = None;
            act = Some(AccountsAction::LaunchAccount(acc.id.clone()));
        }
    });

    ui.painter().rect_stroke(
        card_rect,
        Rounding::same(11.0),
        Stroke::new(1.0_f32, border_col),
    );

    act
}

fn render_add_account_card(ui: &mut egui::Ui, width: f32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let bg = if resp.hovered() {
        Color32::from_rgba_unmultiplied(40, 40, 46, 242)
    } else {
        Color32::from_rgba_unmultiplied(28, 28, 32, 235)
    };
    let border = if resp.hovered() {
        Color32::from_rgba_unmultiplied(200, 198, 212, 88)
    } else {
        Color32::from_rgba_unmultiplied(200, 198, 212, 42)
    };

    ui.painter().rect_filled(rect, Rounding::same(11.0), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(11.0), Stroke::new(1.0_f32, border));

    let circle_c = pos2(rect.center().x, rect.center().y - 22.0);
    ui.painter().circle_filled(
        circle_c,
        19.0,
        if resp.hovered() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 12)
        },
    );
    ui.painter()
        .circle_stroke(circle_c, 19.0, Stroke::new(1.0_f32, GLASS_BORDER));
    draw_plus(
        ui.painter(),
        circle_c,
        18.0,
        if resp.hovered() {
            Color32::WHITE
        } else {
            TEXT_PRIMARY
        },
    );

    ui.painter().text(
        pos2(rect.center().x, rect.center().y + 14.0),
        egui::Align2::CENTER_CENTER,
        "新增 Riot 帳號",
        egui::FontId::proportional(13.5),
        TEXT_PRIMARY,
    );
    ui.painter().text(
        pos2(rect.center().x, rect.center().y + 34.0),
        egui::Align2::CENTER_CENTER,
        "密碼透過本機加密儲存",
        egui::FontId::proportional(11.0),
        TEXT_MUTED,
    );

    resp.clicked()
}

fn render_card_context_menu(
    ctx: &egui::Context,
    acc: &AccountRecord,
    state: &mut AccountsUiState,
    can_bind_current: bool,
) -> Option<AccountsAction> {
    let mut act = None;
    let mut close_menu = false;

    egui::Area::new(egui::Id::new("acc_ctx_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(0.0, 0.0))
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            if resp.clicked() {
                close_menu = true;
            }
        });

    let screen = ctx.screen_rect();
    let menu_h = if can_bind_current { 152.0 } else { 126.0 };
    let pos = pos2(
        state
            .menu_anchor
            .x
            .clamp(screen.left() + 8.0, screen.right() - 184.0),
        state
            .menu_anchor
            .y
            .clamp(screen.top() + 8.0, screen.bottom() - menu_h - 16.0),
    );

    egui::Window::new("acc_card_menu")
        .order(egui::Order::Tooltip)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .fixed_pos(pos)
        .fixed_size(vec2(174.0, menu_h))
        .frame(
            Frame::none()
                .fill(Color32::from_rgb(28, 28, 32))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
                .rounding(Rounding::same(8.0))
                .shadow(glass_shadow())
                .inner_margin(vec2(6.0, 6.0)),
        )
        .show(ctx, |ui| {
            if menu_item_btn(ui, "編輯與檢視憑證", TEXT_PRIMARY) {
                state.drawer = AccountsDrawer::AccountForm(AccountFormState::from_record(acc));
                close_menu = true;
            }
            if menu_item_btn(ui, "複製帳號資訊", ALLY_COLOR) {
                act = Some(AccountsAction::CopyAccountInfo(acc.id.clone()));
                close_menu = true;
            }
            if can_bind_current && menu_item_btn(ui, "綁定目前登入 ID / 牌位", ALLY_COLOR) {
                act = Some(AccountsAction::BindCurrentProfile(acc.id.clone()));
                close_menu = true;
            }
            if menu_item_btn(
                ui,
                if acc.is_default {
                    "已是啟動預設"
                } else {
                    "設為啟動預設"
                },
                TEXT_PRIMARY,
            ) {
                act = Some(AccountsAction::SetDefaultAccount(acc.id.clone()));
                close_menu = true;
            }
            ui.add_space(2.0);
            paint_hairline(ui);
            ui.add_space(2.0);
            if menu_item_btn(ui, "移除帳號…", DANGER_COLOR) {
                state.pending_removal = Some(acc.id.clone());
                close_menu = true;
            }
        });

    if close_menu {
        state.open_menu_id = None;
    }
    act
}

fn render_right_drawer(
    ctx: &egui::Context,
    vault: &mut AccountVault,
    state: &mut AccountsUiState,
    opacity: f32,
) -> Option<AccountsAction> {
    let mut act = None;
    let mut close_drawer = false;
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("acc_drawer_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(8, 8, 10, 155));
            if resp.clicked() {
                close_drawer = true;
            }
        });

    let drawer_w = (screen.width() * 0.38).clamp(350.0, 420.0);
    egui::Window::new("accounts_right_drawer")
        .order(egui::Order::Foreground)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .movable(false)
        .fixed_pos(pos2(screen.right() - drawer_w - 10.0, screen.top() + 54.0))
        .fixed_size(vec2(drawer_w, screen.height() - 64.0))
        .frame(
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(28, 28, 32, 248))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
                .rounding(Rounding::same(12.0))
                .shadow(glass_shadow())
                .inner_margin(18.0),
        )
        .show(ctx, |ui| {
            let drawer_mode = std::mem::replace(&mut state.drawer, AccountsDrawer::Closed);
            match drawer_mode {
                AccountsDrawer::Closed => {}
                AccountsDrawer::Settings => {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("自動登入設定")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("控制切換帳號與啟動遊戲行為")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if close_icon_btn(ui) {
                                close_drawer = true;
                            }
                        });
                    });

                    ui.add_space(10.0);
                    paint_hairline(ui);
                    ui.add_space(10.0);

                    let s = &mut vault.settings;
                    setting_toggle_row(
                        ui,
                        "開啟 VRC 時自動登入預設帳號",
                        "偵測到遊戲尚未開啟時自動以預設帳號拉起",
                        &mut s.auto_login_on_launch,
                    );
                    setting_toggle_row(
                        ui,
                        "切換前自動關閉執行中的遊戲",
                        "結束 VALORANT 與 Riot Client 以釋放檔案鎖定",
                        &mut s.kill_before_switch,
                    );
                    setting_toggle_row(
                        ui,
                        "Session 過期自動退回帳密填入",
                        "當快取權杖失效時自動改為模擬輸入帳密",
                        &mut s.fallback_autofill,
                    );
                    setting_toggle_row(
                        ui,
                        "登入後直接啟動 VALORANT",
                        "關閉時僅登入並停留在 Riot Client 畫面",
                        &mut s.launch_valorant,
                    );

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("RiotClientServices.exe 路徑")
                                .size(12.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let ok = Path::new(&s.riot_client_path).exists();
                            ui.label(
                                RichText::new(if ok { "已偵測" } else { "找不到路徑" })
                                    .size(11.0)
                                    .color(if ok { SUCCESS_COLOR } else { WARNING_COLOR }),
                            );
                        });
                    });
                    ui.add_space(5.0);
                    styled_text_input(
                        ui,
                        "riot_client_path",
                        &mut s.riot_client_path,
                        r"C:\Riot Games\Riot Client\RiotClientServices.exe",
                        true,
                    );

                    ui.with_layout(Layout::bottom_up(Align::RIGHT), |ui| {
                        ui.add_space(2.0);
                        if primary_red_btn(ui, "btn_save_autologin_cfg", "完成並儲存", 112.0) {
                            act = Some(AccountsAction::SaveSettings);
                            close_drawer = true;
                        }
                    });

                    if !close_drawer {
                        state.drawer = AccountsDrawer::Settings;
                    }
                }
                AccountsDrawer::AccountForm(mut form) => {
                    let is_edit = form.editing_id.is_some();
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(if is_edit {
                                    "編輯帳號資料"
                                } else {
                                    "新增 Riot 帳號"
                                })
                                .size(15.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("密碼透過本機加密儲存")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if close_icon_btn(ui) {
                                close_drawer = true;
                            }
                        });
                    });

                    ui.add_space(10.0);
                    paint_hairline(ui);
                    ui.add_space(10.0);

                    let form_scope_id = form
                        .editing_id
                        .clone()
                        .unwrap_or_else(|| "new_account".to_string());

                    egui::ScrollArea::vertical()
                        .id_salt("acc_form_scroll")
                        .drag_to_scroll(false)
                        .max_height(screen.height() - 195.0)
                        .show(ui, |ui| {
                            ui.push_id(form_scope_id, |ui| {
                                ui.label(
                                    RichText::new("帳號別名 *").size(12.0).color(TEXT_SECONDARY),
                                );
                                ui.add_space(5.0);
                                styled_text_input(
                                    ui,
                                    "alias",
                                    &mut form.alias,
                                    "輸入自訂顯示名稱",
                                    false,
                                );

                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new("Riot ID（選填，登入後會自動偵測）")
                                        .size(12.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(5.0);
                                styled_text_input(
                                    ui,
                                    "riot_id",
                                    &mut form.riot_id,
                                    "Name#TAG",
                                    true,
                                );

                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new("Riot 登入帳號 (Username) *")
                                        .size(12.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(5.0);
                                styled_text_input(
                                    ui,
                                    "username",
                                    &mut form.username,
                                    "登入 Riot Client 的帳號名稱",
                                    true,
                                );

                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new("登入密碼 *").size(12.0).color(TEXT_SECONDARY),
                                );
                                ui.add_space(5.0);
                                styled_password_input(
                                    ui,
                                    "password",
                                    &mut form.password,
                                    &mut form.show_password,
                                    "輸入密碼",
                                );

                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("區服").size(12.0).color(TEXT_SECONDARY),
                                        );
                                        ui.horizontal(|ui| {
                                            for r in ["AP", "KR", "NA", "EU"] {
                                                if ui
                                                    .selectable_label(form.region == r, r)
                                                    .clicked()
                                                {
                                                    form.region = r.to_string();
                                                }
                                            }
                                        });
                                    });
                                    ui.add_space(14.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("分組").size(12.0).color(TEXT_SECONDARY),
                                        );
                                        ui.horizontal(|ui| {
                                            for g in ["本帳", "小號"] {
                                                if ui.selectable_label(form.group == g, g).clicked()
                                                {
                                                    form.group = g.to_string();
                                                }
                                            }
                                        });
                                    });
                                });

                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("卡面風格").size(12.0).color(TEXT_SECONDARY),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for th in AccountTheme::all() {
                                        if ui
                                            .selectable_label(form.theme == th, th.label())
                                            .clicked()
                                        {
                                            form.theme = th;
                                        }
                                    }
                                });

                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("登入方式偏好")
                                        .size(12.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.radio_value(
                                    &mut form.login_mode,
                                    LoginMode::SessionFirst,
                                    "優先 Session 秒切，過期自動退回帳密填入",
                                );
                                ui.radio_value(
                                    &mut form.login_mode,
                                    LoginMode::AutofillOnly,
                                    "僅帳密自動填入（每次重新輸入登入）",
                                );

                                ui.add_space(8.0);
                                ui.checkbox(
                                    &mut form.is_default,
                                    "設為開啟 VRC 時預設自動登入帳號",
                                );

                                if let Some(ref err) = form.error {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(err).size(12.0).color(DANGER_COLOR));
                                }
                            });
                        });

                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            if let Some(ref eid) = form.editing_id {
                                if ui
                                    .add(egui::Button::new(
                                        RichText::new("移除…").size(12.0).color(DANGER_COLOR),
                                    ))
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    state.pending_removal = Some(eid.clone());
                                }
                                if compact_outline_btn(
                                    ui,
                                    "btn_copy_acc_info",
                                    "複製帳號資訊",
                                    opacity,
                                ) {
                                    act = Some(AccountsAction::CopyAccountInfo(eid.clone()));
                                }
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primary_red_btn(ui, "btn_save_acc_form", "儲存帳號", 96.0) {
                                    if form.alias.trim().is_empty()
                                        || form.username.trim().is_empty()
                                    {
                                        form.error = Some("請填寫帳號別名與 Riot 登入帳號".into());
                                    } else {
                                        act = Some(AccountsAction::SaveAccount(form.clone()));
                                        close_drawer = true;
                                    }
                                }
                                if compact_outline_btn(ui, "btn_cancel_acc_form", "取消", opacity)
                                {
                                    close_drawer = true;
                                }
                            });
                        });
                    });

                    if !close_drawer {
                        state.drawer = AccountsDrawer::AccountForm(form);
                    }
                }
            }
        });

    if close_drawer {
        state.drawer = AccountsDrawer::Closed;
    }
    act
}

fn render_launch_overlay(
    ctx: &egui::Context,
    progress: &AutoLoginProgress,
) -> Option<AccountsAction> {
    let mut act = None;
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("launch_overlay_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(8, 8, 10, 185));
        });

    let pal = theme_palette(progress.theme);
    let modal_w = (screen.width() - 32.0).clamp(320.0, 460.0);

    egui::Window::new("launch_execution_sheet")
        .order(egui::Order::Foreground)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(modal_w, 370.0))
        .frame(
            Frame::none()
                .fill(Color32::from_rgb(28, 28, 32))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
                .rounding(Rounding::same(12.0))
                .shadow(glass_shadow()),
        )
        .show(ctx, |ui| {
            // Top Target Banner
            Frame::none()
                .fill(pal.top_left)
                .rounding(Rounding {
                    nw: 12.0,
                    ne: 12.0,
                    sw: 0.0,
                    se: 0.0,
                })
                .inner_margin(vec2(18.0, 14.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let rank_col = parse_hex_color(&progress.rank_color);
                        let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            r,
                            Rounding::same(8.0),
                            Color32::from_rgba_unmultiplied(20, 20, 24, 225),
                        );
                        draw_rank_hex(ui.painter(), r.center(), 22.0, rank_col);

                        ui.vertical(|ui| {
                            let heading = if progress.error.is_some() {
                                "自動登入遇到錯誤"
                            } else if progress.done {
                                "切換與啟動完成"
                            } else {
                                "正在切換帳號並啟動"
                            };
                            ui.label(
                                RichText::new(heading)
                                    .size(14.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!("{} · {}", progress.alias, progress.riot_id))
                                    .size(12.0)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
                            );
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if progress.done || progress.error.is_some() {
                                let btn_label = if progress.error.is_none() {
                                    "前往對戰總覽"
                                } else {
                                    "關閉"
                                };
                                let btn_fill = if progress.error.is_none() {
                                    SUCCESS_COLOR
                                } else {
                                    DANGER_COLOR
                                };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(btn_label)
                                                .size(12.0)
                                                .strong()
                                                .color(Color32::BLACK),
                                        )
                                        .fill(btn_fill),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    act = Some(AccountsAction::CloseLaunchOverlay);
                                }
                            } else if ui
                                .add(egui::Button::new(
                                    RichText::new("取消").size(12.0).color(TEXT_SECONDARY),
                                ))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                act = Some(AccountsAction::CancelLaunch);
                            }
                        });
                    });
                });

            // 2px Progress Track
            let pct = if progress.done {
                1.0
            } else {
                ((progress.step_index as f32 + if progress.paused_2fa { 0.5 } else { 0.25 }) / 5.0)
                    .clamp(0.08, 0.96)
            };
            let (track_r, _) = ui.allocate_exact_size(vec2(modal_w, 2.5), egui::Sense::hover());
            ui.painter().rect_filled(
                track_r,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            );
            let fill_col = if progress.error.is_some() {
                DANGER_COLOR
            } else if progress.done {
                SUCCESS_COLOR
            } else if progress.paused_2fa {
                WARNING_COLOR
            } else {
                ACCENT_RED
            };
            ui.painter().rect_filled(
                Rect::from_min_size(track_r.min, vec2(track_r.width() * pct, track_r.height())),
                Rounding::ZERO,
                fill_col,
            );

            Frame::none().inner_margin(vec2(18.0, 14.0)).show(ui, |ui| {
                // 5-Step Vertical Timeline
                for (idx, step_label) in AUTO_LOGIN_STEPS.iter().enumerate() {
                    let is_done = progress.done || idx < progress.step_index;
                    let is_current = !progress.done && idx == progress.step_index;
                    let is_2fa = is_current && progress.paused_2fa && idx == 3;
                    let (dot_col, txt_col) = if is_done {
                        (SUCCESS_COLOR, TEXT_SECONDARY)
                    } else if is_2fa {
                        (WARNING_COLOR, WARNING_COLOR)
                    } else if is_current {
                        (TEXT_PRIMARY, TEXT_PRIMARY)
                    } else {
                        (
                            Color32::from_rgba_unmultiplied(255, 255, 255, 50),
                            TEXT_MUTED,
                        )
                    };
                    ui.horizontal(|ui| {
                        let (dr, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                        if is_done || is_current {
                            ui.painter().circle_filled(dr.center(), 4.5, dot_col);
                        } else {
                            ui.painter().circle_stroke(
                                dr.center(),
                                4.5,
                                Stroke::new(1.2_f32, dot_col),
                            );
                        }
                        ui.label(RichText::new(*step_label).size(12.0).color(txt_col));
                    });
                    ui.add_space(5.0);
                }

                if progress.paused_2fa && progress.error.is_none() {
                    ui.add_space(6.0);
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(245, 185, 66, 22))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(245, 185, 66, 90),
                        ))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(vec2(10.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("若 Riot Client 出現 2FA 驗證，輸入後點擊繼續")
                                        .size(11.5)
                                        .color(WARNING_COLOR),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("已完成驗證，繼續")
                                                    .size(11.5)
                                                    .strong()
                                                    .color(Color32::BLACK),
                                            )
                                            .fill(WARNING_COLOR),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        act = Some(AccountsAction::Resume2FA);
                                    }
                                });
                            });
                        });
                }

                if let Some(ref err) = progress.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(12.0).color(DANGER_COLOR));
                }

                ui.add_space(8.0);
                paint_hairline(ui);
                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .max_height(88.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &progress.logs {
                            ui.label(
                                RichText::new(line)
                                    .size(11.0)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
                            );
                        }
                    });
            });
        });

    act
}

fn render_toast(ctx: &egui::Context, msg: &str) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("accounts_toast"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos2(screen.right() - 280.0, screen.bottom() - 52.0))
        .show(ctx, |ui| {
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(34, 34, 39, 245))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
                .rounding(Rounding::same(8.0))
                .shadow(glass_shadow())
                .inner_margin(vec2(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(248.0);
                    ui.horizontal(|ui| {
                        let (dr, _) =
                            ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                        ui.painter().circle_filled(dr.center(), 3.5, SUCCESS_COLOR);
                        ui.label(RichText::new(msg).size(12.0).color(TEXT_PRIMARY));
                    });
                });
        });
}

fn status_tag(ui: &mut egui::Ui, label: &str, color: Color32) {
    Frame::none()
        .fill(Color32::from_rgba_unmultiplied(20, 20, 24, 225))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 175),
        ))
        .rounding(Rounding::same(5.0))
        .inner_margin(vec2(7.0, 3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
                let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_r.center(), 3.0, color);
                ui.label(RichText::new(label).size(10.5).strong().color(color));
            });
        });
}

fn compact_outline_btn(ui: &mut egui::Ui, id: &str, label: &str, opacity: f32) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.5),
        TEXT_SECONDARY,
    );
    let w = galley.size().x + 20.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let _ = id;
    ui.painter().rect_filled(
        rect,
        Rounding::same(7.0),
        if resp.hovered() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            glass_panel_fill(opacity)
        },
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(7.0),
        Stroke::new(1.0_f32, GLASS_BORDER),
    );
    ui.painter().galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        if resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    resp.clicked()
}

fn icon_outline_btn<F>(
    ui: &mut egui::Ui,
    _id: &str,
    label: &str,
    opacity: f32,
    draw_icon: F,
) -> bool
where
    F: FnOnce(&egui::Painter, egui::Pos2, Color32),
{
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.0),
        TEXT_SECONDARY,
    );
    let w = 10.0 + 13.0 + 6.0 + galley.size().x + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().rect_filled(
        rect,
        Rounding::same(7.0),
        if resp.hovered() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            glass_panel_fill(opacity)
        },
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(7.0),
        Stroke::new(1.0_f32, GLASS_BORDER),
    );
    let fg = if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    draw_icon(ui.painter(), pos2(rect.left() + 16.5, rect.center().y), fg);
    ui.painter().galley(
        pos2(rect.left() + 29.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    resp.clicked()
}

fn menu_item_btn(ui: &mut egui::Ui, label: &str, color: Color32) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(5.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
        );
    }
    ui.painter().text(
        pos2(rect.left() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        color,
    );
    resp.clicked()
}

fn setting_toggle_row(ui: &mut egui::Ui, title: &str, subtitle: &str, value: &mut bool) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width() - 48.0);
            ui.label(RichText::new(title).size(12.5).color(TEXT_PRIMARY));
            ui.label(RichText::new(subtitle).size(11.0).color(TEXT_MUTED));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 18.0), egui::Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                *value = !*value;
            }
            let bg = if *value {
                ACCENT_RED
            } else {
                Color32::from_rgb(18, 18, 22)
            };
            ui.painter().rect_filled(rect, Rounding::same(9.0), bg);
            ui.painter().rect_stroke(
                rect,
                Rounding::same(9.0),
                Stroke::new(1.0_f32, GLASS_BORDER),
            );
            let knob_x = if *value {
                rect.right() - 9.0
            } else {
                rect.left() + 9.0
            };
            ui.painter()
                .circle_filled(pos2(knob_x, rect.center().y), 6.5, Color32::WHITE);
        });
    });
    ui.add_space(8.0);
}

fn close_icon_btn(ui: &mut egui::Ui) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(6.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
        );
    }
    draw_close(
        ui.painter(),
        rect.center(),
        12.0,
        if resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    resp.clicked()
}

fn primary_red_btn(ui: &mut egui::Ui, _id: &str, label: &str, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let bg = if resp.hovered() {
        Color32::from_rgb(255, 90, 104)
    } else {
        ACCENT_RED
    };
    ui.painter().rect_filled(rect, Rounding::same(8.0), bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.5),
        Color32::WHITE,
    );
    resp.clicked()
}

fn styled_text_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    hint: &str,
    monospace: bool,
) {
    let te_id = ui.make_persistent_id(("vrc_input", id_salt));
    let has_focus = ui.memory(|m| m.has_focus(te_id));
    let w = ui.available_width();
    let font = if monospace {
        egui::FontId::monospace(13.0)
    } else {
        egui::FontId::proportional(13.0)
    };
    let base_stroke = if has_focus {
        Stroke::new(1.5_f32, ALLY_COLOR)
    } else {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(200, 198, 212, 42))
    };

    let frame_out = Frame::none()
        .fill(Color32::from_rgb(18, 18, 22))
        .stroke(base_stroke)
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.set_width((w - 24.0).max(80.0));
            ui.add(
                egui::TextEdit::singleline(value)
                    .id(te_id)
                    .hint_text(RichText::new(hint).size(12.5).color(TEXT_MUTED))
                    .font(font)
                    .frame(false)
                    .desired_width(f32::INFINITY),
            )
        });

    let te_resp = frame_out.inner;
    let box_resp = frame_out.response.interact(egui::Sense::click());
    if box_resp.hovered() || te_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
        if !has_focus {
            ui.painter().rect_stroke(
                frame_out.response.rect,
                Rounding::same(8.0),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(200, 198, 212, 86)),
            );
        }
    }
    if box_resp.clicked() && !te_resp.has_focus() {
        te_resp.request_focus();
    }
}

fn styled_password_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    show_password: &mut bool,
    hint: &str,
) -> Rect {
    let te_id = ui.make_persistent_id(("vrc_input", id_salt));
    let has_focus = ui.memory(|m| m.has_focus(te_id));
    let w = ui.available_width();
    let toggle_w = 28.0;
    let text_w = (w - 24.0 - toggle_w - 6.0).max(80.0);
    let base_stroke = if has_focus {
        Stroke::new(1.5_f32, ALLY_COLOR)
    } else {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(200, 198, 212, 42))
    };

    let frame_out = Frame::none()
        .fill(Color32::from_rgb(18, 18, 22))
        .stroke(base_stroke)
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 6.0))
        .show(ui, |ui| {
            ui.set_width((w - 24.0).max(80.0));
            ui.horizontal(|ui| {
                let te_resp = ui.add(
                    egui::TextEdit::singleline(value)
                        .id(te_id)
                        .password(!*show_password)
                        .hint_text(RichText::new(hint).size(12.5).color(TEXT_MUTED))
                        .font(egui::FontId::monospace(13.0))
                        .frame(false)
                        .desired_width(text_w),
                );
                ui.add_space(6.0);
                let (t_rect, t_resp) =
                    ui.allocate_exact_size(vec2(toggle_w, 24.0), egui::Sense::click());
                let t_resp = t_resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if *show_password { "隱藏密碼" } else { "顯示密碼" });
                if t_resp.hovered() {
                    ui.painter().rect_filled(
                        t_rect,
                        Rounding::same(5.0),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                    );
                }
                crate::ui::icons::draw_eye(
                    ui.painter(),
                    t_rect.center(),
                    16.0,
                    if t_resp.hovered() || *show_password {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                    !*show_password,
                );
                if t_resp.clicked() {
                    *show_password = !*show_password;
                }
                (te_resp, t_resp.hovered(), t_rect)
            })
            .inner
        });

    let (te_resp, toggle_hovered, t_rect) = frame_out.inner;
    let box_hovered = !toggle_hovered
        && ui.rect_contains_pointer(frame_out.response.rect);
    if box_hovered || (!toggle_hovered && te_resp.hovered()) {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    if !has_focus && (box_hovered || te_resp.hovered()) {
        ui.painter().rect_stroke(
            frame_out.response.rect,
            Rounding::same(8.0),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(200, 198, 212, 86)),
        );
    }
    if !toggle_hovered
        && !te_resp.has_focus()
        && ui.rect_contains_pointer(frame_out.response.rect)
        && ui.input(|i| i.pointer.primary_clicked())
    {
        te_resp.request_focus();
    }
    t_rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::store::demo_preview_accounts;
    use crate::ui::tests::{click, frame, label};

    #[test]
    fn menu_and_editor_both_request_removal_before_deleting() {
        let mut vault = AccountVault {
            accounts: demo_preview_accounts(),
            ..Default::default()
        };
        let acc = vault.accounts[0].clone();
        for menu in [true, false] {
            let ctx = egui::Context::default();
            crate::ui::theme::install_cjk_fonts(&ctx);
            crate::ui::theme::apply_hud_visuals(&ctx, 0.86);
            let size = vec2(920.0, 580.0);
            let mut state = AccountsUiState::default();
            if menu {
                state.open_menu_id = Some(acc.id.clone());
                state.menu_anchor = pos2(670.0, 520.0);
            } else {
                state.drawer =
                    AccountsDrawer::AccountForm(AccountFormState::from_record(&acc));
            }
            let mut show = |ctx: &egui::Context| {
                let action = if menu {
                    render_card_context_menu(ctx, &acc, &mut state, true)
                } else {
                    render_right_drawer(ctx, &mut vault, &mut state, 0.86)
                };
                assert!(action.is_none());
            };
            for _ in 0..3 {
                frame(&ctx, size, vec![], &mut show);
            }
            let output = frame(&ctx, size, vec![], &mut show);
            let button = label(&output, if menu { "移除帳號…" } else { "移除…" });
            assert!(button.bottom() < size.y);
            frame(&ctx, size, click(button.center()), &mut show);
            assert_eq!(state.pending_removal.as_ref(), Some(&acc.id));
        }
    }

    #[test]
    fn filters_and_sorts_without_reordering_the_vault() {
        let accounts = demo_preview_accounts();
        let mut state = AccountsUiState {
            sort: AccountSort::Recent,
            ..Default::default()
        };
        let list = visible_accounts(&accounts, &state);
        assert_eq!(list[0].id, "demo-acc-1");
        assert_eq!(list.last().unwrap().id, "demo-acc-3");
        assert_eq!(accounts[3].id, "demo-acc-4");
        state.search_query = " NiGhT ".into();
        assert_eq!(visible_accounts(&accounts, &state)[0].id, "demo-acc-2");
        state.filter_group = "本帳".into();
        assert!(visible_accounts(&accounts, &state).is_empty());
    }

    #[test]
    fn removal_requires_explicit_confirmation_and_targets_the_selected_account() {
        let ctx = egui::Context::default();
        let vault = AccountVault {
            accounts: demo_preview_accounts(),
            ..Default::default()
        };
        let size = vec2(920.0, 580.0);
        let mut state = AccountsUiState::default();
        let mut deleted = vec![];
        for confirm in [false, true] {
            state.pending_removal = Some(vault.accounts[1].id.clone());
            let mut render = |ctx: &egui::Context| {
                if let AccountsAction::DeleteAccount(id) = removal_dialog(ctx, &mut state, &vault) {
                    deleted.push(id);
                }
            };
            for _ in 0..3 {
                frame(&ctx, size, vec![], &mut render);
            }
            let out = frame(&ctx, size, vec![], &mut render);
            label(&out, &vault.accounts[1].alias);
            let button = label(&out, if confirm { "確認移除" } else { "取消" });
            frame(&ctx, size, click(button.center()), &mut render);
            assert!(state.pending_removal.is_none());
            assert_eq!(deleted.len(), usize::from(confirm));
        }
        assert_eq!(deleted[0], vault.accounts[1].id);
    }

    #[test]
    fn password_toggle_reveals_and_hides_password() {
        let ctx = egui::Context::default();
        let size = vec2(420.0, 120.0);
        let pw = std::cell::RefCell::new("my-secret-pw".to_string());
        let show = std::cell::Cell::new(false);
        let eye_pos = std::cell::Cell::new(egui::Pos2::ZERO);
        let mut render = |ctx: &egui::Context| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut pw_ref = pw.borrow_mut();
                let mut s = show.get();
                let rect = styled_password_input(ui, "test_pw", &mut pw_ref, &mut s, "輸入密碼");
                show.set(s);
                eye_pos.set(rect.center());
            });
        };

        for _ in 0..2 {
            frame(&ctx, size, vec![], &mut render);
        }
        assert!(!show.get());

        frame(&ctx, size, click(eye_pos.get()), &mut render);
        assert!(show.get());

        frame(&ctx, size, click(eye_pos.get()), &mut render);
        assert!(!show.get());
    }

    #[test]
    fn parses_standard_shared_account_clipboard_and_prompts_autofill() {
        let sample = "帳號: kaze_alt\n密碼: s3cr3t!\nRiot ID: Kaze#TW02\n區服: kr\n";
        let parsed = parse_shared_account_clipboard(sample).unwrap();
        assert_eq!(parsed.username, "kaze_alt");
        assert_eq!(parsed.password, "s3cr3t!");
        assert_eq!(parsed.riot_id, "Kaze#TW02");
        assert_eq!(parsed.alias, "Kaze");
        assert_eq!(parsed.region, "KR");

        assert!(parse_shared_account_clipboard("just random clipboard text").is_none());
        assert!(parse_shared_account_clipboard("帳號: only_user").is_none());

        let ctx = egui::Context::default();
        let size = vec2(920.0, 580.0);
        let mut state = AccountsUiState::default();
        state.drawer = AccountsDrawer::AccountForm(AccountFormState::new_empty());
        state.pending_clipboard_import = Some(parsed);
        let mut render = |ctx: &egui::Context| {
            clipboard_import_dialog(ctx, &mut state);
        };
        for _ in 0..2 {
            frame(&ctx, size, vec![], &mut render);
        }
        let out = frame(&ctx, size, vec![], &mut render);
        let apply_btn = label(&out, "自動帶入");
        frame(&ctx, size, click(apply_btn.center()), &mut render);
        assert!(state.pending_clipboard_import.is_none());
        match &state.drawer {
            AccountsDrawer::AccountForm(form) => {
                assert_eq!(form.username, "kaze_alt");
                assert_eq!(form.password, "s3cr3t!");
                assert_eq!(form.riot_id, "Kaze#TW02");
                assert_eq!(form.region, "KR");
            }
            _ => panic!("expected AccountForm drawer"),
        }
    }
}

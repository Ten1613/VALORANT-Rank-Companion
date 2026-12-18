use crate::accounts::autologin::{is_riot_client_running, spawn_auto_login, AutoLoginProgress};
use crate::accounts::dpapi::{protect_string_b64, unprotect_string_b64};
use crate::accounts::store::{
    bind_profile_to_account, capture_current_session, delete_session_snapshot, format_rank_label,
    load_vault, save_vault, sync_active_player_metadata, AccountRecord, AccountVault,
};
use crate::config::{load_settings, save_settings};
use crate::models::{AppSettings, GamePhase, MatchSnapshot, PlayerRow};
use crate::riot::catalog::ValorantCatalog;
use crate::riot::match_service::{rebind_hide_names, rebind_tracked_weapon, MatchService};
use crate::ui::accounts::{render_accounts_tab, AccountsAction, AccountsUiState};
use crate::ui::dashboard::{
    render_match_banner, render_overview, render_titlebar, render_waiting_state, DashboardTab,
    TitlebarAction, WaitingAction,
};
use crate::ui::loadout::{render_loadout_viewer, render_player_drawer};
use crate::ui::overlay::{render_overlay, OverlayAction};
use crate::ui::textures::TextureCache;
use crate::ui::theme::{apply_hud_visuals, install_cjk_fonts, paint_hud_backdrop};
use crate::updater::{
    check_for_update, cleanup_old_binary, current_version, download_and_replace_exe,
    UpdateReleaseInfo,
};
use egui::{vec2, CursorIcon, Frame, ResizeDirection, Rounding};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

pub const DASHBOARD_MIN_SIZE: [f32; 2] = [760.0, 480.0];
const RESIZE_EDGE: f32 = 8.0;
const RESIZE_GRIP: f32 = 18.0;

pub(super) fn can_drag_titlebar(ctx: &egui::Context) -> bool {
    let screen = ctx.screen_rect();
    ctx.input(|input| {
        input
            .pointer
            .press_origin()
            .is_none_or(|pos| resize_direction(screen, pos).is_none())
    })
}

fn resize_direction(rect: egui::Rect, pos: egui::Pos2) -> Option<ResizeDirection> {
    if !rect.contains(pos) {
        return None;
    }
    let left = pos.x - rect.left() < RESIZE_EDGE;
    let right = rect.right() - pos.x < RESIZE_EDGE;
    let top = pos.y - rect.top() < RESIZE_EDGE;
    let bottom = rect.bottom() - pos.y < RESIZE_EDGE;

    if rect.right() - pos.x < RESIZE_GRIP && rect.bottom() - pos.y < RESIZE_GRIP {
        return Some(ResizeDirection::SouthEast);
    }
    match (left, right, top, bottom) {
        (true, false, true, false) => Some(ResizeDirection::NorthWest),
        (false, true, true, false) => Some(ResizeDirection::NorthEast),
        (true, false, false, true) => Some(ResizeDirection::SouthWest),
        (false, false, true, false) => Some(ResizeDirection::North),
        (false, false, false, true) => Some(ResizeDirection::South),
        (true, false, false, false) => Some(ResizeDirection::West),
        (false, true, false, false) => Some(ResizeDirection::East),
        _ => None,
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn resize_hit_targets_include_the_visible_corner_grip() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, DASHBOARD_MIN_SIZE.into());
        assert_eq!(
            resize_direction(screen, screen.right_bottom() - vec2(12.0, 12.0)),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(
            resize_direction(screen, screen.right_center() - vec2(5.0, 0.0)),
            Some(ResizeDirection::East)
        );
        assert_eq!(
            resize_direction(screen, screen.center_top() + vec2(0.0, 5.0)),
            Some(ResizeDirection::North)
        );
        assert_eq!(resize_direction(screen, screen.center()), None);
    }
}

pub enum PollerCommand {
    Refresh,
    CatalogLoaded,
    SetWeapon(String),
    SetHideNames(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    Dashboard,
    Overlay,
}

#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub overlay: bool,
    pub tab: DashboardTab,
    pub explicit_tab: bool,
    pub inspect_index: Option<usize>,
    pub expand_overlay_index: Option<usize>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            overlay: false,
            tab: DashboardTab::Accounts,
            explicit_tab: false,
            inspect_index: None,
            expand_overlay_index: None,
        }
    }
}

pub fn parse_launch_options(args: &[String]) -> LaunchOptions {
    let mut opts = LaunchOptions::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--overlay" => opts.overlay = true,
            "--tab" if i + 1 < args.len() => {
                if args[i + 1].eq_ignore_ascii_case("overview") {
                    opts.tab = DashboardTab::Overview;
                    opts.explicit_tab = true;
                } else if args[i + 1].eq_ignore_ascii_case("loadouts") {
                    opts.tab = DashboardTab::Loadouts;
                    opts.explicit_tab = true;
                } else if args[i + 1].eq_ignore_ascii_case("accounts") {
                    opts.tab = DashboardTab::Accounts;
                    opts.explicit_tab = true;
                }
                i += 1;
            }
            "--inspect" if i + 1 < args.len() => {
                opts.inspect_index = args[i + 1].parse::<usize>().ok();
                i += 1;
            }
            "--expand" if i + 1 < args.len() => {
                opts.expand_overlay_index = args[i + 1].parse::<usize>().ok();
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    opts
}

#[derive(Default)]
struct UpdateUiState {
    available: Option<UpdateReleaseInfo>,
    dismissed: bool,
    downloading: bool,
    error: Option<String>,
    restart_exe: Option<std::path::PathBuf>,
}

pub struct VrcApp {
    runtime: Arc<Runtime>,
    snapshot: Arc<Mutex<Arc<MatchSnapshot>>>,
    is_refreshing: Arc<AtomicBool>,
    settings: AppSettings,
    display_dirty: bool,
    cmd_tx: mpsc::UnboundedSender<PollerCommand>,
    textures: TextureCache,
    window_mode: WindowMode,
    dashboard_size: egui::Vec2,
    active_tab: DashboardTab,
    inspected_player: Option<PlayerRow>,
    loadout_selected_puuid: String,
    loadout_category: String,
    overlay_expanded_puuid: Option<String>,
    selected_weapon: String,
    click_through_flag: Arc<AtomicBool>,
    vault: AccountVault,
    accounts_ui: AccountsUiState,
    auto_login_progress: Arc<Mutex<AutoLoginProgress>>,
    auto_login_cancel: Arc<AtomicBool>,
    auto_login_resume_2fa: Arc<AtomicBool>,
    startup_auto_login_pending: bool,
    pending_switch_to_overview: bool,
    last_launched_account_id: Option<String>,
    active_account_id: Option<String>,
    manual_refresh_history: Vec<std::time::Instant>,
    refresh_cooldown_until: Option<std::time::Instant>,
    update_state: Arc<Mutex<UpdateUiState>>,
    _hotkey_manager: Option<GlobalHotKeyManager>,
    toggle_hotkey_id: Option<u32>,
}

impl VrcApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: Arc<Runtime>,
        launch: LaunchOptions,
    ) -> Self {
        install_cjk_fonts(&cc.egui_ctx);
        cleanup_old_binary();

        let settings = load_settings();
        apply_hud_visuals(&cc.egui_ctx, settings.ui_opacity);

        let catalog_arc = Arc::new(RwLock::new(ValorantCatalog::default()));
        let is_refreshing = Arc::new(AtomicBool::new(false));

        let service = MatchService::new();
        let initial_snap = service.disconnected_snapshot(&settings.weapon, None);
        let initial_inspected = launch
            .inspect_index
            .and_then(|idx| initial_snap.players.get(idx).cloned());
        let initial_overlay_expanded = launch
            .expand_overlay_index
            .and_then(|idx| initial_snap.players.get(idx).map(|p| p.puuid.clone()));

        let snapshot_arc = Arc::new(Mutex::new(Arc::new(initial_snap)));
        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<PollerCommand>();

        // 1. Fetch ValorantCatalog independently so it never blocks user commands
        let bg_catalog_loader = catalog_arc.clone();
        let bg_ctx_cat = cc.egui_ctx.clone();
        let cat_cmd_tx = cmd_tx.clone();
        runtime.spawn(async move {
            let fetched = ValorantCatalog::fetch_all().await;
            if let Ok(mut w) = bg_catalog_loader.write() {
                *w = fetched;
            }
            let _ = cat_cmd_tx.send(PollerCommand::CatalogLoaded);
            bg_ctx_cat.request_repaint();
        });

        // 2. Background poller with preemptive command handling
        let bg_snapshot = snapshot_arc.clone();
        let bg_catalog = catalog_arc.clone();
        let bg_refreshing = is_refreshing.clone();
        let bg_ctx = cc.egui_ctx.clone();
        let init_settings = settings.clone();

        runtime.spawn(async move {
            let mut svc = service;
            let mut cur_settings = init_settings;
            let mut next_force_refresh = false;

            loop {
                let force_refresh = std::mem::take(&mut next_force_refresh);
                bg_refreshing.store(true, Ordering::Relaxed);
                let catalog_snap = bg_catalog
                    .read()
                    .map(|g| g.clone())
                    .unwrap_or_default();

                let mut preempted_cmd: Option<PollerCommand> = None;

                tokio::select! {
                    snap = svc.fetch_live_snapshot(&catalog_snap, &cur_settings.weapon, cur_settings.hide_names, force_refresh) => {
                        if let Ok(mut guard) = bg_snapshot.lock() {
                            *guard = Arc::new(snap);
                        }
                        bg_ctx.request_repaint();
                    }
                    maybe_cmd = cmd_rx.recv() => {
                        preempted_cmd = maybe_cmd;
                    }
                }
                bg_refreshing.store(false, Ordering::Relaxed);

                if let Some(cmd) = preempted_cmd {
                    apply_poller_command(
                        cmd,
                        &mut cur_settings,
                        &mut next_force_refresh,
                    );
                    while let Ok(more) = cmd_rx.try_recv() {
                        apply_poller_command(
                            more,
                            &mut cur_settings,
                            &mut next_force_refresh,
                        );
                    }
                    continue;
                }

                let wait_secs = cur_settings.cooldown.clamp(3, 60);
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait_secs)) => {}
                    maybe_cmd = cmd_rx.recv() => {
                        if let Some(cmd) = maybe_cmd {
                            apply_poller_command(
                                cmd,
                                &mut cur_settings,
                                &mut next_force_refresh,
                            );
                            while let Ok(more) = cmd_rx.try_recv() {
                                apply_poller_command(
                                    more,
                                    &mut cur_settings,
                                    &mut next_force_refresh,
                                );
                            }
                        }
                    }
                }
            }
        });

        let (hotkey_manager, toggle_hotkey_id) = match GlobalHotKeyManager::new() {
            Ok(mgr) => {
                let hk = HotKey::new(Some(Modifiers::ALT), Code::KeyV);
                let id = hk.id();
                if mgr.register(hk).is_ok() {
                    (Some(mgr), Some(id))
                } else {
                    (Some(mgr), None)
                }
            }
            Err(_) => (None, None),
        };

        let visible_flag = Arc::new(AtomicBool::new(true));
        let click_through_flag = Arc::new(AtomicBool::new(settings.click_through));
        if let Some(hk_id) = toggle_hotkey_id {
            let hk_ctx = cc.egui_ctx.clone();
            let hk_vis = visible_flag;
            let hk_ct = click_through_flag.clone();
            std::thread::spawn(move || {
                let mut cached_hwnd: isize = find_vrc_window();
                let mut last_toggle = std::time::Instant::now() - Duration::from_secs(1);
                while let Ok(event) = GlobalHotKeyEvent::receiver().recv() {
                    if event.id == hk_id && event.state == HotKeyState::Pressed {
                        let now = std::time::Instant::now();
                        if now.duration_since(last_toggle) < Duration::from_millis(220) {
                            continue;
                        }
                        last_toggle = now;

                        if cached_hwnd == 0 {
                            cached_hwnd = find_vrc_window();
                        }
                        if hk_ct.load(Ordering::Relaxed) {
                            hk_ct.store(false, Ordering::Relaxed);
                            hk_vis.store(true, Ordering::Relaxed);
                            show_vrc_window(cached_hwnd, true);
                            hk_ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
                            hk_ctx.request_repaint();
                            continue;
                        }
                        let next_vis = !hk_vis.load(Ordering::Relaxed);
                        hk_vis.store(next_vis, Ordering::Relaxed);
                        show_vrc_window(cached_hwnd, next_vis);
                        if next_vis {
                            hk_ctx.request_repaint();
                        }
                    }
                }
            });
        }

        let vault = load_vault();
        let startup_auto_login_pending = vault.settings.auto_login_on_launch
            && !is_riot_client_running()
            && vault.accounts.iter().any(|a| a.is_default);

        let initial_tab = if launch.explicit_tab {
            launch.tab
        } else {
            DashboardTab::Accounts
        };

        let update_state = Arc::new(Mutex::new(UpdateUiState::default()));
        let bg_update = update_state.clone();
        let bg_ctx_upd = cc.egui_ctx.clone();
        runtime.spawn(async move {
            if let Some(info) = check_for_update().await {
                if let Ok(mut g) = bg_update.lock() {
                    g.available = Some(info);
                }
                bg_ctx_upd.request_repaint();
            }
        });

        let selected_weapon = settings.weapon.clone();
        Self {
            runtime: runtime.clone(),
            snapshot: snapshot_arc,
            is_refreshing,
            settings,
            display_dirty: false,
            cmd_tx,
            textures: TextureCache::new(runtime),
            window_mode: if launch.overlay {
                WindowMode::Overlay
            } else {
                WindowMode::Dashboard
            },
            dashboard_size: vec2(1220.0, 780.0),
            active_tab: initial_tab,
            inspected_player: initial_inspected,
            loadout_selected_puuid: String::new(),
            loadout_category: "全部".to_string(),
            overlay_expanded_puuid: initial_overlay_expanded,
            selected_weapon,
            click_through_flag,
            vault,
            accounts_ui: AccountsUiState::default(),
            auto_login_progress: Arc::new(Mutex::new(AutoLoginProgress::default())),
            auto_login_cancel: Arc::new(AtomicBool::new(false)),
            auto_login_resume_2fa: Arc::new(AtomicBool::new(false)),
            startup_auto_login_pending,
            pending_switch_to_overview: false,
            last_launched_account_id: None,
            active_account_id: None,
            manual_refresh_history: Vec::new(),
            refresh_cooldown_until: None,
            update_state,
            _hotkey_manager: hotkey_manager,
            toggle_hotkey_id,
        }
    }

    fn refresh_cooldown_secs(&mut self) -> u64 {
        let Some(until) = self.refresh_cooldown_until else {
            return 0;
        };
        let now = std::time::Instant::now();
        if now >= until {
            self.refresh_cooldown_until = None;
            0
        } else {
            (until - now).as_secs().saturating_add(1)
        }
    }

    fn trigger_manual_refresh(&mut self) {
        if self.is_refreshing.load(Ordering::Relaxed) {
            return;
        }
        let remain = self.refresh_cooldown_secs();
        if remain > 0 {
            self.accounts_ui
                .push_toast(format!("重新整理過於頻繁，請稍候 {remain} 秒"));
            return;
        }
        let now = std::time::Instant::now();
        self.manual_refresh_history
            .retain(|t| now.duration_since(*t) < Duration::from_secs(30));
        self.manual_refresh_history.push(now);

        let cooldown = if self.manual_refresh_history.len() >= 3 {
            self.accounts_ui
                .push_toast("偵測到連續重新整理，已冷卻 20 秒避免觸發 Riot 限流");
            20
        } else {
            5
        };
        self.refresh_cooldown_until = Some(now + Duration::from_secs(cooldown));
        let _ = self.cmd_tx.send(PollerCommand::Refresh);
    }

    fn handle_accounts_action(
        &mut self,
        action: AccountsAction,
        ctx: &egui::Context,
        snapshot: &MatchSnapshot,
    ) {
        match action {
            AccountsAction::None => {}
            AccountsAction::SaveSettings => {
                if let Err(e) = save_vault(&self.vault) {
                    self.accounts_ui.push_toast(e);
                    return;
                }
                self.accounts_ui.push_toast("已儲存自動登入設定");
            }
            AccountsAction::SaveAccount(form) => {
                if form.is_default {
                    for acc in &mut self.vault.accounts {
                        acc.is_default = false;
                    }
                }

                if let Some(ref edit_id) = form.editing_id {
                    if let Some(acc) = self.vault.accounts.iter_mut().find(|a| &a.id == edit_id) {
                        acc.alias = form.alias.trim().to_string();
                        acc.riot_id = form.riot_id.trim().to_string();
                        acc.username = form.username.trim().to_string();
                        acc.region = form.region.clone();
                        acc.group = form.group.clone();
                        acc.login_mode = form.login_mode;
                        acc.theme = form.theme;
                        acc.is_default = form.is_default;
                        if !form.password.is_empty() {
                            if let Ok(enc) = protect_string_b64(&form.password) {
                                acc.password_dpapi_b64 = enc;
                            }
                        }
                    }
                    self.accounts_ui
                        .push_toast(format!("已更新帳號「{}」", form.alias.trim()));
                } else {
                    let id = format!("acc-{}", chrono::Utc::now().timestamp_millis());
                    let enc_pw = match protect_string_b64(&form.password) {
                        Ok(e) => e,
                        Err(err) => {
                            self.accounts_ui.push_toast(err);
                            return;
                        }
                    };
                    self.vault.accounts.push(AccountRecord {
                        id,
                        puuid: None,
                        alias: form.alias.trim().to_string(),
                        riot_id: form.riot_id.trim().to_string(),
                        username: form.username.trim().to_string(),
                        password_dpapi_b64: enc_pw,
                        region: form.region,
                        group: form.group,
                        rank_label: "未定級".to_string(),
                        rank_color: "#7B8A9E".to_string(),
                        player_card_url: None,
                        theme: form.theme,
                        login_mode: form.login_mode,
                        session_saved_at: None,
                        last_used_at: None,
                        is_default: form.is_default,
                    });
                    self.accounts_ui
                        .push_toast(format!("已加密儲存「{}」", form.alias.trim()));
                }

                let _ = save_vault(&self.vault);
            }
            AccountsAction::DeleteAccount(id) => {
                if let Some(pos) = self.vault.accounts.iter().position(|a| a.id == id) {
                    let removed = self.vault.accounts.remove(pos);
                    if let Err(err) = save_vault(&self.vault) {
                        self.vault.accounts.insert(pos, removed);
                        self.accounts_ui.push_toast(err);
                        return;
                    }
                    if let Err(err) = delete_session_snapshot(&id) {
                        self.accounts_ui
                            .push_toast(format!("已移除帳號，但無法刪除本機登入快照（{err}）"));
                        return;
                    }
                    self.accounts_ui
                        .push_toast(format!("已移除「{}」", removed.alias));
                }
            }
            AccountsAction::SetDefaultAccount(id) => {
                let mut target_alias = String::new();
                for acc in &mut self.vault.accounts {
                    acc.is_default = acc.id == id;
                    if acc.is_default {
                        target_alias = acc.alias.clone();
                    }
                }
                let _ = save_vault(&self.vault);
                if !target_alias.is_empty() {
                    self.accounts_ui
                        .push_toast(format!("已設「{target_alias}」為啟動預設"));
                }
            }
            AccountsAction::CopyAccountInfo(id) => {
                let Some(acc) = self.vault.accounts.iter().find(|a| a.id == id) else {
                    return;
                };
                let password = if acc.password_dpapi_b64.is_empty() {
                    String::new()
                } else {
                    unprotect_string_b64(&acc.password_dpapi_b64).unwrap_or_default()
                };
                let mut lines = vec![
                    format!("帳號: {}", acc.username),
                    format!("密碼: {}", password),
                ];
                if !acc.riot_id.trim().is_empty() {
                    lines.push(format!("Riot ID: {}", acc.riot_id.trim()));
                }
                if !acc.region.trim().is_empty() {
                    lines.push(format!("區服: {}", acc.region.trim()));
                }
                ctx.copy_text(lines.join("\n"));
                self.accounts_ui
                    .push_toast(format!("已複製「{}」的帳號資訊", acc.alias));
            }
            AccountsAction::CaptureCurrentSession => {
                let profile = snapshot.logged_in_profile.as_ref();
                let target_id = profile
                    .and_then(|p| {
                        self.vault
                            .accounts
                            .iter()
                            .find(|a| {
                                !p.puuid.is_empty()
                                    && a.puuid
                                        .as_deref()
                                        .map(|ap| ap.eq_ignore_ascii_case(&p.puuid))
                                        == Some(true)
                            })
                            .or_else(|| {
                                self.vault.accounts.iter().find(|a| {
                                    !a.riot_id.is_empty()
                                        && a.riot_id.eq_ignore_ascii_case(&p.riot_id)
                                })
                            })
                    })
                    .map(|a| a.id.clone())
                    .or_else(|| {
                        self.last_launched_account_id
                            .as_ref()
                            .filter(|id| self.vault.accounts.iter().any(|a| &a.id == *id))
                            .cloned()
                    })
                    .or_else(|| {
                        if self.vault.accounts.len() == 1 {
                            Some(self.vault.accounts[0].id.clone())
                        } else {
                            None
                        }
                    });

                match target_id {
                    Some(id) => match capture_current_session(&id) {
                        Ok(ts) => {
                            if let Some(acc) = self.vault.accounts.iter_mut().find(|a| a.id == id) {
                                acc.session_saved_at = Some(ts);
                            }
                            if let Some(p) = profile {
                                bind_profile_to_account(&mut self.vault, &id, p);
                            }
                            let _ = save_vault(&self.vault);
                            let label = profile
                                .map(|p| p.riot_id.as_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or("目前帳號");
                            self.accounts_ui
                                .push_toast(format!("已擷取 {label} 的 Session 快照"));
                        }
                        Err(err) => self.accounts_ui.push_toast(err),
                    },
                    None => self
                        .accounts_ui
                        .push_toast("請先透過「切換並啟動」或右鍵「綁定目前登入 ID / 牌位」"),
                }
            }
            AccountsAction::BindCurrentProfile(id) => {
                if let Some(ref profile) = snapshot.logged_in_profile {
                    bind_profile_to_account(&mut self.vault, &id, profile);
                    let _ = save_vault(&self.vault);
                    self.accounts_ui.push_toast(format!(
                        "已綁定 {} · {}",
                        profile.riot_id,
                        format_rank_label(&profile.rank)
                    ));
                } else {
                    self.accounts_ui.push_toast("尚未偵測到已登入的 Riot 帳號");
                }
            }
            AccountsAction::LaunchAccount(id) => {
                let Some(acc) = self.vault.accounts.iter().find(|a| a.id == id).cloned() else {
                    return;
                };
                self.last_launched_account_id = Some(id);
                self.pending_switch_to_overview = true;

                spawn_auto_login(
                    &self.runtime,
                    acc,
                    self.vault.settings.clone(),
                    self.auto_login_progress.clone(),
                    self.auto_login_cancel.clone(),
                    self.auto_login_resume_2fa.clone(),
                    self.cmd_tx.clone(),
                    ctx.clone(),
                );
            }
            AccountsAction::CancelLaunch => {
                self.auto_login_cancel.store(true, Ordering::Relaxed);
                self.pending_switch_to_overview = false;
                if let Ok(mut g) = self.auto_login_progress.lock() {
                    g.active = false;
                }
                self.accounts_ui.push_toast("已取消自動登入");
            }
            AccountsAction::Resume2FA => {
                self.auto_login_resume_2fa.store(true, Ordering::Relaxed);
            }
            AccountsAction::CloseLaunchOverlay => {
                let completed_cleanly = if let Ok(mut g) = self.auto_login_progress.lock() {
                    let ok = g.done && g.error.is_none();
                    g.active = false;
                    ok
                } else {
                    false
                };
                if completed_cleanly {
                    self.active_tab = DashboardTab::Overview;
                    self.pending_switch_to_overview = false;
                }
            }
        }
    }

    fn apply_immediate_weapon_change(&self, weapon: &str) {
        if let Ok(mut guard) = self.snapshot.lock() {
            rebind_tracked_weapon(Arc::make_mut(&mut *guard), weapon);
        }
    }

    fn switch_window_mode(&mut self, ctx: &egui::Context, mode: WindowMode) {
        if self.window_mode == WindowMode::Dashboard
            && mode == WindowMode::Overlay
            && !ctx.input(|input| input.viewport().maximized.unwrap_or(false))
        {
            self.dashboard_size = ctx
                .input(|input| input.viewport().inner_rect)
                .map(|rect| rect.size())
                .unwrap_or_else(|| ctx.screen_rect().size());
        }
        self.window_mode = mode;
        self.inspected_player = None;
        match mode {
            WindowMode::Overlay => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(380.0, 360.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(460.0, 580.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    if self.settings.always_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    },
                ));
            }
            WindowMode::Dashboard => {
                self.settings.click_through = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    egui::WindowLevel::Normal,
                ));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(
                    DASHBOARD_MIN_SIZE.into(),
                ));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.dashboard_size));
            }
        }
    }

    fn poll_global_hotkey(&mut self, _ctx: &egui::Context) {
        self.settings.click_through = self.click_through_flag.load(Ordering::Relaxed);
    }

    fn handle_window_resize(&self, ctx: &egui::Context, is_maximized: bool) {
        if is_maximized || self.settings.click_through {
            return;
        }
        let rect = ctx.screen_rect();
        let Some(pos) = ctx.input(|i| {
            if i.pointer.primary_pressed() {
                i.pointer.press_origin()
            } else {
                i.pointer.hover_pos()
            }
        }) else {
            return;
        };
        if let Some(d) = resize_direction(rect, pos) {
            let cursor = match d {
                ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
                ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
                ResizeDirection::West | ResizeDirection::East => CursorIcon::ResizeHorizontal,
                ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
            };
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
            }
            ctx.set_cursor_icon(cursor);
        }
    }
}

fn apply_poller_command(
    cmd: PollerCommand,
    cur_settings: &mut AppSettings,
    force_refresh: &mut bool,
) {
    match cmd {
        PollerCommand::Refresh => {
            *force_refresh = true;
        }
        PollerCommand::CatalogLoaded => {}
        PollerCommand::SetWeapon(w) => {
            cur_settings.weapon = w;
            // Only the foreground holds the latest density, font and opacity settings.
        }
        PollerCommand::SetHideNames(hide) => {
            cur_settings.hide_names = hide;
        }
    }
}

impl eframe::App for VrcApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.settings.click_through {
            self.click_through_flag.store(true, Ordering::Relaxed);
        }
        self.poll_global_hotkey(ctx);
        self.textures.poll_uploads(ctx);
        let refresh_cooldown = self.refresh_cooldown_secs();
        let refreshing = self.is_refreshing.load(Ordering::Relaxed);
        let auto_login_active = self
            .auto_login_progress
            .lock()
            .map(|g| g.active)
            .unwrap_or(false);
        let update_downloading = self
            .update_state
            .lock()
            .map(|g| g.downloading)
            .unwrap_or(false);
        let repaint_ms = if refreshing
            || refresh_cooldown > 0
            || auto_login_active
            || update_downloading
            || self.accounts_ui.toast.is_some()
        {
            120
        } else {
            450
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));

        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.trigger_manual_refresh();
        }

        let snapshot = self
            .snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone());

        if self.startup_auto_login_pending {
            self.startup_auto_login_pending = false;
            if let Some(def_id) = self
                .vault
                .accounts
                .iter()
                .find(|a| a.is_default)
                .map(|a| a.id.clone())
            {
                self.active_tab = DashboardTab::Accounts;
                self.handle_accounts_action(AccountsAction::LaunchAccount(def_id), ctx, &snapshot);
            }
        }

        if let Ok(mut g) = self.auto_login_progress.lock() {
            if let Some(ts) = g.captured_session_at.take() {
                let target_id = g.account_id.clone();
                drop(g);
                if let Some(acc) = self.vault.accounts.iter_mut().find(|a| a.id == target_id) {
                    acc.session_saved_at = Some(ts);
                }
                let _ = save_vault(&self.vault);
            }
        }

        if snapshot.phase != GamePhase::Disconnected && self.pending_switch_to_overview {
            self.active_tab = DashboardTab::Overview;
            self.pending_switch_to_overview = false;
        }
        if let Some(ref profile) = snapshot.logged_in_profile {
            let mut changed = sync_active_player_metadata(
                &mut self.vault,
                profile,
                self.last_launched_account_id.as_deref(),
            );
            // Record a detected session once, without writing the vault on every repaint.
            if let Some(active) = self.vault.accounts.iter_mut().find(|a| {
                !profile.puuid.is_empty()
                    && a.puuid
                        .as_deref()
                        .is_some_and(|p| p.eq_ignore_ascii_case(&profile.puuid))
            }) {
                if self.active_account_id.as_ref() != Some(&active.id) {
                    self.active_account_id = Some(active.id.clone());
                    active.last_used_at = Some(snapshot.updated_at);
                    changed = true;
                }
            }
            if changed {
                let _ = save_vault(&self.vault);
            }
        } else if snapshot.phase == GamePhase::Disconnected {
            self.active_account_id = None;
        }

        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        let shell_rounding = if is_maximized {
            Rounding::ZERO
        } else {
            Rounding::same(14.0)
        };

        let before = (
            self.settings.ui_opacity,
            self.settings.overlay_font_adjust,
            self.settings.detailed_rows,
            self.settings.always_on_top,
            self.settings.hide_names,
            self.settings.show_skin_icons,
        );

        egui::CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let shell_rect = ui.max_rect();
                paint_hud_backdrop(
                    ui.painter(),
                    shell_rect,
                    shell_rounding,
                    self.settings.ui_opacity,
                );

                ui.allocate_ui(shell_rect.size(), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.window_mode == WindowMode::Overlay {
                        let act = render_overlay(
                            ui,
                            &snapshot,
                            &mut self.settings,
                            self.toggle_hotkey_id.is_some(),
                            refreshing,
                            refresh_cooldown,
                            &mut self.overlay_expanded_puuid,
                            &mut self.textures,
                        );
                        match act {
                            OverlayAction::None => {}
                            OverlayAction::ToggleAlwaysOnTop => {
                                self.settings.always_on_top = !self.settings.always_on_top;
                                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                                    if self.settings.always_on_top {
                                        egui::WindowLevel::AlwaysOnTop
                                    } else {
                                        egui::WindowLevel::Normal
                                    },
                                ));
                            }
                            OverlayAction::Refresh => {
                                self.trigger_manual_refresh();
                            }
                            OverlayAction::ExpandDashboard => {
                                self.switch_window_mode(ctx, WindowMode::Dashboard);
                            }
                        }
                        return;
                    }

                    match render_titlebar(
                        ui,
                        &snapshot,
                        self.active_tab,
                        is_maximized,
                        refreshing,
                        refresh_cooldown,
                        &mut self.settings,
                        self.toggle_hotkey_id.is_some(),
                    ) {
                        TitlebarAction::None => {}
                        TitlebarAction::SelectTab(tab) => {
                            self.active_tab = tab;
                            self.inspected_player = None;
                        }
                        TitlebarAction::Refresh => {
                            self.trigger_manual_refresh();
                        }
                        TitlebarAction::SwitchToOverlay => {
                            self.switch_window_mode(ctx, WindowMode::Overlay);
                        }
                    }

                    Frame::none()
                        .inner_margin(if ui.ctx().screen_rect().height() < 650.0 {
                            vec2(18.0, 10.0)
                        } else {
                            vec2(28.0, 20.0)
                        })
                        .show(ui, |ui| {
                            if self.active_tab == DashboardTab::Loadouts
                                && snapshot.phase != GamePhase::Disconnected
                            {
                                render_loadout_viewer(
                                    ui,
                                    ctx,
                                    &snapshot.players,
                                    &mut self.loadout_selected_puuid,
                                    &mut self.loadout_category,
                                    &mut self.textures,
                                    self.settings.ui_opacity,
                                );
                                return;
                            }
                            let body_height = ui.available_height();
                            egui::ScrollArea::vertical()
                                .id_salt(("body", self.active_tab))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    if self.active_tab == DashboardTab::Accounts {
                                        let progress = self
                                            .auto_login_progress
                                            .lock()
                                            .map(|g| g.clone())
                                            .unwrap_or_default();
                                        let act = render_accounts_tab(
                                            ui,
                                            &mut self.vault,
                                            &snapshot,
                                            &mut self.accounts_ui,
                                            &progress,
                                            &mut self.textures,
                                            self.settings.ui_opacity,
                                        );
                                        self.handle_accounts_action(act, ctx, &snapshot);
                                        return;
                                    }

                                    if snapshot.phase == GamePhase::Disconnected {
                                        match render_waiting_state(
                                            ui,
                                            &snapshot,
                                            refreshing,
                                            refresh_cooldown,
                                            self.settings.ui_opacity,
                                        ) {
                                            WaitingAction::None => {}
                                            WaitingAction::GoAccounts => {
                                                self.active_tab = DashboardTab::Accounts;
                                            }
                                            WaitingAction::Refresh => {
                                                self.trigger_manual_refresh();
                                            }
                                        }
                                        return;
                                    }

                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    let start_y = ui.next_widget_position().y;
                                    if let Some(new_weapon) = render_match_banner(
                                        ui,
                                        &snapshot,
                                        &mut self.selected_weapon,
                                        &mut self.settings.detailed_rows,
                                        &mut self.textures,
                                        self.settings.ui_opacity,
                                    ) {
                                        self.settings.weapon = new_weapon.clone();
                                        self.display_dirty = true;
                                        self.apply_immediate_weapon_change(&new_weapon);
                                        let _ =
                                            self.cmd_tx.send(PollerCommand::SetWeapon(new_weapon));
                                    }

                                    ui.add_space(6.0);
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    let room =
                                        body_height - (ui.next_widget_position().y - start_y);
                                    if let Some(player) = render_overview(
                                        ui,
                                        &snapshot,
                                        &mut self.textures,
                                        &self.settings,
                                        room,
                                    ) {
                                        self.inspected_player = Some(player.clone());
                                    }
                                });
                        });
                });
            });

        self.handle_window_resize(ctx, is_maximized);
        if !is_maximized && !self.settings.click_through {
            let p = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("resize_grip"),
            ));
            let corner = ctx.screen_rect().right_bottom();
            for offset in [6.0, 10.0, 14.0] {
                p.line_segment(
                    [corner - vec2(offset, 4.0), corner - vec2(4.0, offset)],
                    egui::Stroke::new(1.0_f32, crate::ui::theme::TEXT_MUTED.gamma_multiply(0.70)),
                );
            }
        }

        if before.0 != self.settings.ui_opacity {
            apply_hud_visuals(ctx, self.settings.ui_opacity);
        }
        if before.4 != self.settings.hide_names {
            if let Ok(mut guard) = self.snapshot.lock() {
                rebind_hide_names(Arc::make_mut(&mut *guard), self.settings.hide_names);
            }
            let _ = self
                .cmd_tx
                .send(PollerCommand::SetHideNames(self.settings.hide_names));
        }
        self.display_dirty |= before
            != (
                self.settings.ui_opacity,
                self.settings.overlay_font_adjust,
                self.settings.detailed_rows,
                self.settings.always_on_top,
                self.settings.hide_names,
                self.settings.show_skin_icons,
            );
        if self.display_dirty && !ctx.input(|i| i.pointer.any_down()) {
            save_settings(&self.settings);
            self.display_dirty = false;
        }

        if let Some(ref player) = self.inspected_player.clone() {
            let keep =
                render_player_drawer(ctx, player, &mut self.textures, self.settings.ui_opacity);
            if !keep {
                self.inspected_player = None;
            }
        }

        self.render_update_dialog(ctx);
    }
}

impl VrcApp {
    fn render_update_dialog(&self, ctx: &egui::Context) {
        let (info, dismissed, downloading, error, restart_exe) = {
            let Ok(g) = self.update_state.lock() else {
                return;
            };
            (
                g.available.clone(),
                g.dismissed,
                g.downloading,
                g.error.clone(),
                g.restart_exe.clone(),
            )
        };

        if let Some(exe) = restart_exe {
            let _ = std::process::Command::new(&exe).spawn();
            std::process::exit(0);
        }

        let Some(info) = info else {
            return;
        };
        if dismissed {
            return;
        }

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("vrc_update_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(6, 6, 8, 175),
                );
            });

        let mut open = true;
        let mut start_download = false;
        let mut dismiss = false;
        let mut open_page = false;

        egui::Window::new("發現新版本")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .default_width(380.0)
            .frame(
                Frame::none()
                    .fill(egui::Color32::from_rgb(28, 28, 34))
                    .stroke(egui::Stroke::new(1.0_f32, crate::ui::theme::GLASS_BORDER_STRONG))
                    .rounding(Rounding::same(12.0))
                    .shadow(crate::ui::theme::glass_shadow())
                    .inner_margin(vec2(18.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(
                    egui::RichText::new(format!(
                        "新版本 {} 已發布（目前版本 v{}）",
                        info.version,
                        current_version()
                    ))
                    .size(14.0)
                    .strong()
                    .color(crate::ui::theme::TEXT_PRIMARY),
                );
                if !info.notes.is_empty() {
                    Frame::none()
                        .fill(egui::Color32::from_rgb(20, 20, 24))
                        .stroke(egui::Stroke::new(1.0_f32, crate::ui::theme::GLASS_BORDER))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(vec2(10.0, 8.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(130.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(&info.notes)
                                            .size(12.0)
                                            .color(crate::ui::theme::TEXT_SECONDARY),
                                    );
                                });
                        });
                }
                if let Some(ref err) = error {
                    ui.label(
                        egui::RichText::new(err)
                            .size(12.0)
                            .color(crate::ui::theme::DANGER_COLOR),
                    );
                }
                ui.add_space(4.0);
                if downloading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(15.0));
                        ui.label(
                            egui::RichText::new("正在下載並套用更新，完成後將自動重啟…")
                                .size(12.5)
                                .color(crate::ui::theme::ALLY_COLOR),
                        );
                    });
                } else {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if info.download_url.is_some() {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("立即更新").color(egui::Color32::WHITE),
                                    )
                                    .fill(crate::ui::theme::ACCENT_RED)
                                    .min_size(vec2(96.0, 32.0)),
                                )
                                .clicked()
                            {
                                start_download = true;
                            }
                        } else if !info.html_url.is_empty()
                            && ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("前往下載").color(egui::Color32::WHITE),
                                    )
                                    .fill(crate::ui::theme::ACCENT_RED)
                                    .min_size(vec2(96.0, 32.0)),
                                )
                                .clicked()
                        {
                            open_page = true;
                        }
                        if ui
                            .add_sized([84.0, 32.0], egui::Button::new("稍後再說"))
                            .clicked()
                        {
                            dismiss = true;
                        }
                    });
                }
            });

        if start_download {
            if let Some(url) = info.download_url {
                if let Ok(mut g) = self.update_state.lock() {
                    g.downloading = true;
                    g.error = None;
                }
                let upd_arc = self.update_state.clone();
                let ctx_clone = ctx.clone();
                self.runtime.spawn(async move {
                    let res = download_and_replace_exe(&url).await;
                    if let Ok(mut g) = upd_arc.lock() {
                        g.downloading = false;
                        match res {
                            Ok(exe) => g.restart_exe = Some(exe),
                            Err(err) => g.error = Some(err),
                        }
                    }
                    ctx_clone.request_repaint();
                });
            }
        } else if open_page {
            ctx.open_url(egui::OpenUrl::new_tab(info.html_url));
            dismiss = true;
        }

        if dismiss || !open {
            if let Ok(mut g) = self.update_state.lock() {
                g.dismissed = true;
            }
        }
    }
}

#[cfg(windows)]
fn find_vrc_window() -> isize {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
    }
    let title: Vec<u16> = "VRC\0".encode_utf16().collect();
    unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) }
}

#[cfg(not(windows))]
fn find_vrc_window() -> isize {
    0
}

#[cfg(windows)]
fn show_vrc_window(hwnd: isize, show: bool) {
    if hwnd == 0 {
        return;
    }
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindowAsync(h_wnd: isize, n_cmd_show: i32) -> i32;
        fn IsIconic(h_wnd: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(h_wnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn SetForegroundWindow(h_wnd: isize) -> i32;
        fn BringWindowToTop(h_wnd: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    unsafe {
        if !show {
            ShowWindowAsync(hwnd, SW_HIDE);
            return;
        }
        let cmd = if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW };
        ShowWindowAsync(hwnd, cmd);

        let fg = GetForegroundWindow();
        let fg_tid = if fg != 0 {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
        SetForegroundWindow(hwnd);
        BringWindowToTop(hwnd);
        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

#[cfg(not(windows))]
fn show_vrc_window(_hwnd: isize, _show: bool) {}

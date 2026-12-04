#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calendar;

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

const REMIND_EVERY_MIN: u64 = 20;
const PAUSE_MIN: u64 = 60;
const AWAY_AFTER_SECS: u64 = 5 * 60;
const CHECK_EVERY: Duration = Duration::from_secs(30);
const SCREEN_MARGIN: i32 = 16;
const MAX_SNOOZE_MIN: u64 = 24 * 60;
const POSITIONS: [&str; 6] = ["top-left", "top-right", "middle-left", "middle-right", "bottom-left", "bottom-right"];
const APP_HOST: &str = "tauri.localhost";

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    stretch: bool,
    email: Option<String>,
    refresh_token: Option<String>,
    calendar_lost: bool,
    position: String,
    #[serde(skip)]
    was_reset: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            stretch: true,
            email: None,
            refresh_token: None,
            calendar_lost: false,
            position: "bottom-right".into(),
            was_reset: false,
        }
    }
}

pub struct AppSettings(Mutex<Settings>);
struct NextReminder(Mutex<Instant>);

/// Logs the real error and returns a message that is safe to show in the window.
fn fail(action: &str, e: impl std::fmt::Display) -> String {
    eprintln!("failed to {action}: {e}");
    format!("Couldn't {action}. Try again.")
}

fn settings_path(app: &AppHandle) -> tauri::Result<std::path::PathBuf> {
    Ok(app.path().app_local_data_dir()?.join("settings.json"))
}

/// Returns the saved settings, or None on first run. A damaged file is kept as settings.json.bad and replaced by defaults.
fn load_settings(app: &AppHandle) -> Res<Option<Settings>> {
    let path = settings_path(app)?;
    if !path.exists() {
        return Ok(None);
    }
    match serde_json::from_slice(&std::fs::read(&path)?) {
        Ok(settings) => Ok(Some(settings)),
        Err(e) => {
            eprintln!("settings file is damaged, starting fresh: {e}");
            std::fs::rename(&path, path.with_extension("json.bad"))?;
            let settings = Settings { was_reset: true, ..Settings::default() };
            save_settings(app, &settings)?;
            Ok(Some(settings))
        }
    }
}

/// Writes to a temp file and renames it over the old one, so a crash mid-write never leaves a half file.
pub fn save_settings(app: &AppHandle, settings: &Settings) -> Res<()> {
    let path = settings_path(app)?;
    std::fs::create_dir_all(path.parent().ok_or("settings path has no folder")?)?;
    let temp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(&serde_json::to_vec_pretty(settings)?)?;
    file.sync_all()?;
    std::fs::rename(temp, path)?;
    Ok(())
}

fn update_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Res<()> {
    let state = app.state::<AppSettings>();
    let mut settings = state.0.lock().unwrap();
    change(&mut settings);
    settings.was_reset = false;
    save_settings(app, &settings)
}

fn schedule_in(app: &AppHandle, minutes: u64) {
    *app.state::<NextReminder>().0.lock().unwrap() = Instant::now() + Duration::from_secs(minutes * 60);
}

fn remind(app: &AppHandle) {
    if let Err(e) = app.emit_to("main", "remind", ()) {
        eprintln!("failed to send reminder: {e}");
    }
}

fn open_settings(app: &AppHandle) {
    let Some(window) = app.get_webview_window("settings") else { return };
    if let Err(e) = window.show().and_then(|_| window.unminimize()).and_then(|_| window.set_focus()) {
        eprintln!("failed to open settings: {e}");
    }
}

fn idle_secs() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return 0;
    }
    (unsafe { GetTickCount() }.wrapping_sub(info.dwTime) / 1000) as u64
}

fn watch_clock(app: AppHandle) {
    loop {
        std::thread::sleep(CHECK_EVERY);
        let is_due = Instant::now() >= *app.state::<NextReminder>().0.lock().unwrap();
        if !is_due {
            continue;
        }
        schedule_in(&app, REMIND_EVERY_MIN);
        let stretch_on = app.state::<AppSettings>().0.lock().unwrap().stretch;
        let is_showing = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if stretch_on && !is_showing && idle_secs() < AWAY_AFTER_SECS {
            remind(&app);
        }
    }
}

/// Shows the card at the chosen spot and returns that spot, so the card can slide in from its edge.
#[tauri::command]
fn show(app: AppHandle, window: WebviewWindow) -> tauri::Result<String> {
    let position = app.state::<AppSettings>().0.lock().unwrap().position.clone();
    if let Some(monitor) = window.primary_monitor()? {
        let area = monitor.work_area();
        let size = window.outer_size()?;
        let free_x = area.size.width as i32 - size.width as i32;
        let free_y = area.size.height as i32 - size.height as i32;
        let (row, column) = position.split_once('-').unwrap_or(("bottom", "right"));
        let x = if column == "left" { SCREEN_MARGIN } else { free_x - SCREEN_MARGIN };
        let y = match row {
            "top" => SCREEN_MARGIN,
            "middle" => free_y / 2,
            _ => free_y - SCREEN_MARGIN,
        };
        window.set_position(PhysicalPosition::new(area.position.x + x, area.position.y + y))?;
    }
    window.show()?;
    Ok(position)
}

#[tauri::command]
fn hide(window: WebviewWindow) -> tauri::Result<()> {
    window.hide()
}

#[tauri::command]
fn schedule(app: AppHandle, window: WebviewWindow, minutes: u64) -> Result<(), String> {
    if !(1..=MAX_SNOOZE_MIN).contains(&minutes) {
        return Err(fail("snooze", format!("bad snooze length {minutes}")));
    }
    schedule_in(&app, minutes);
    window.hide().map_err(|e| fail("close the card", e))
}

#[derive(Serialize)]
struct Status {
    stretch: bool,
    startup: bool,
    email: Option<String>,
    calendar: bool,
    calendar_lost: bool,
    settings_reset: bool,
    next_event: Option<calendar::Event>,
    position: String,
    next_min: u64,
}

#[tauri::command]
fn status(app: AppHandle) -> Result<Status, String> {
    let settings = app.state::<AppSettings>().0.lock().unwrap().clone();
    let left = app.state::<NextReminder>().0.lock().unwrap().saturating_duration_since(Instant::now());
    Ok(Status {
        stretch: settings.stretch,
        startup: app.autolaunch().is_enabled().map_err(|e| fail("read the startup setting", e))?,
        email: settings.email,
        calendar: calendar::ENABLED,
        calendar_lost: settings.calendar_lost,
        settings_reset: settings.was_reset,
        next_event: calendar::next(&app),
        position: settings.position,
        next_min: left.as_secs().div_ceil(60),
    })
}

#[tauri::command]
fn set_stretch(app: AppHandle, on: bool) -> Result<(), String> {
    update_settings(&app, |s| s.stretch = on).map_err(|e| fail("save the setting", e))?;
    if on {
        schedule_in(&app, REMIND_EVERY_MIN);
    }
    Ok(())
}

#[tauri::command]
fn set_position(app: AppHandle, position: String) -> Result<(), String> {
    if !POSITIONS.contains(&position.as_str()) {
        return Err(fail("move the card", format!("unknown position {position}")));
    }
    update_settings(&app, |s| s.position = position).map_err(|e| fail("save the setting", e))?;
    app.emit_to("main", "preview", ()).map_err(|e| fail("preview the card", e))
}

#[tauri::command]
fn set_startup(app: AppHandle, on: bool) -> Result<(), String> {
    let autolaunch = app.autolaunch();
    let result = if on { autolaunch.enable() } else { autolaunch.disable() };
    result.map_err(|e| fail("change the startup setting", e))
}

#[tauri::command(async)]
fn connect_calendar(app: AppHandle) -> Result<(), String> {
    let (email, refresh_token) =
        calendar::sign_in(&app).map_err(|e| fail("connect to Google Calendar", e))?;
    let protected = calendar::protect(&refresh_token).map_err(|e| fail("save the calendar connection", e))?;
    update_settings(&app, |s| {
        s.email = Some(email);
        s.refresh_token = Some(protected);
        s.calendar_lost = false;
    })
    .map_err(|e| fail("save the calendar connection", e))?;
    open_settings(&app);
    calendar::sync(&app).map_err(|e| fail("read your calendar", e))
}

#[tauri::command]
fn disconnect_calendar(app: AppHandle) -> Result<(), String> {
    let stored = app.state::<AppSettings>().0.lock().unwrap().refresh_token.clone();
    if let Some(stored) = stored {
        calendar::revoke(&stored).map_err(|e| fail("disconnect the calendar", e))?;
    }
    update_settings(&app, |s| {
        s.email = None;
        s.refresh_token = None;
        s.calendar_lost = false;
    })
    .map_err(|e| fail("disconnect the calendar", e))?;
    app.state::<calendar::Upcoming>().0.lock().unwrap().clear();
    Ok(())
}

#[tauri::command]
fn stretch_now(app: AppHandle) {
    remind(&app);
}

#[tauri::command]
fn open_in_calendar(app: AppHandle, window: WebviewWindow, id: String) -> Result<(), String> {
    let link = calendar::link(&app, &id).ok_or_else(|| fail("open the event", format!("no link for event {id}")))?;
    app.opener().open_url(link, None::<&str>).map_err(|e| fail("open the event", e))?;
    window.hide().map_err(|e| fail("close the card", e))
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?,
            &MenuItem::with_id(app, "now", "Stretch now", true, None::<&str>)?,
            &MenuItem::with_id(app, "pause", "Pause 1 hour", true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
        ],
    )?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Stretch Buddy")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open_settings(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => open_settings(app),
            "now" => remind(app),
            "pause" => schedule_in(app, PAUSE_MIN),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open_settings(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_opener::init())
        .manage(NextReminder(Mutex::new(Instant::now() + Duration::from_secs(REMIND_EVERY_MIN * 60))))
        .manage(calendar::Upcoming::default())
        .invoke_handler(tauri::generate_handler![
            show,
            hide,
            schedule,
            status,
            set_stretch,
            set_position,
            set_startup,
            connect_calendar,
            disconnect_calendar,
            stretch_now,
            open_in_calendar
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "settings" {
                    api.prevent_close();
                    if let Err(e) = window.hide() {
                        eprintln!("failed to hide settings: {e}");
                    }
                }
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = match load_settings(&handle)? {
                Some(settings) => settings,
                None => {
                    #[cfg(not(debug_assertions))]
                    app.autolaunch().enable()?;
                    let settings = Settings::default();
                    save_settings(&handle, &settings)?;
                    settings
                }
            };
            let was_reset = settings.was_reset;
            app.manage(AppSettings(Mutex::new(settings)));
            for window in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(&handle, window)?
                    .on_navigation(|url| url.host_str() == Some(APP_HOST))
                    .build()?;
            }
            build_tray(app)?;
            if was_reset {
                open_settings(&handle);
            }
            let clock = handle.clone();
            std::thread::spawn(move || watch_clock(clock));
            if calendar::ENABLED {
                std::thread::spawn(move || calendar::watch(handle));
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start Stretch Buddy");
}

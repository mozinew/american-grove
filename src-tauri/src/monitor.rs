use std::collections::HashSet;
use std::time::Duration;

use american_grove_core::db::course_sync::sync_due_courses;
use american_grove_core::db::level_folders::sync_due_level_folders;
use american_grove_core::db::sm2::{due_card_ids, due_count};
use american_grove_core::{ApiError, AppState};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

const TRAY_ID: &str = "american-grove-tray";

fn tauri_error(context: &str, error: impl std::fmt::Display) -> ApiError {
    ApiError::internal(format!("{context}: {error}"))
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn configure_tray(app: &AppHandle) -> Result<(), ApiError> {
    let show_item = MenuItem::with_id(app, "show", "打开 American Grove", true, None::<&str>)
        .map_err(|error| tauri_error("tray show menu", error))?;
    let review_item = MenuItem::with_id(app, "review", "开始今日复习", true, None::<&str>)
        .map_err(|error| tauri_error("tray review menu", error))?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 American Grove", true, None::<&str>)
        .map_err(|error| tauri_error("tray quit menu", error))?;
    let menu = Menu::with_items(app, &[&show_item, &review_item, &quit_item])
        .map_err(|error| tauri_error("tray menu", error))?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("American Grove")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main_window(app),
            "review" => {
                show_main_window(app);
                let _ = app.emit("navigate", "review");
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder
        .build(app)
        .map_err(|error| tauri_error("tray icon", error))?;
    Ok(())
}

pub fn register_notification_actions(app: &AppHandle) -> Result<(), ApiError> {
    let handle = app.clone();
    app.notification()
        .on_action(move |action| {
            if action.action_id() == "tap" {
                show_main_window(&handle);
                let _ = handle.emit("navigate", "review");
            }
        })
        .map_err(|error| tauri_error("notification action handler", error))
}

fn update_tray(app: &AppHandle, due: i64) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tooltip = if due > 0 {
            format!("American Grove · {due} 张词卡待复习")
        } else {
            "American Grove · 记忆正在生长".to_string()
        };
        let _ = tray.set_tooltip(Some(tooltip));
        #[cfg(target_os = "macos")]
        {
            if due > 0 {
                let _ = tray.set_title(Some(format!(" · {due}")));
            } else {
                let _ = tray.set_title(None::<&str>);
            }
        }
    }
}

pub async fn refresh_tray_badge(app: &AppHandle, state: &AppState) {
    if let Ok(due) = due_count(state, None).await {
        update_tray(app, due);
    }
}

pub fn spawn_due_monitor(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        let mut notified: HashSet<i64> = HashSet::new();
        // Give the webview a moment to attach event listeners before the first scan.
        tokio::time::sleep(Duration::from_secs(3)).await;
        loop {
            match due_card_ids(&state, None).await {
                Ok(ids) => {
                    let due = ids.len() as i64;
                    update_tray(&app, due);
                    let _ = app.emit("due-count", due);
                    let current: HashSet<i64> = ids.iter().copied().collect();
                    notified.retain(|id| current.contains(id));
                    let has_new_due = ids.iter().any(|id| !notified.contains(id));
                    if has_new_due {
                        notified.extend(ids.iter().copied());
                        let title = "American Grove · 复习时间";
                        let body = if due == 1 {
                            "有 1 张词卡等待复习，花几分钟让记忆扎根。".to_string()
                        } else {
                            format!("有 {due} 张词卡等待复习，花几分钟让记忆扎根。")
                        };
                        let shown = app
                            .notification()
                            .builder()
                            .title(title)
                            .body(body)
                            .sound("default")
                            .show();
                        if shown.is_ok() {
                            let _ = app.emit("due-reminder", due);
                        }
                    }
                }
                Err(error) => {
                    eprintln!("[american-grove] due scan failed: {error}");
                }
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

pub fn spawn_course_sync_monitor(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        // Wake frequently; per-course intervals are evaluated inside the core.
        tokio::time::sleep(Duration::from_secs(12)).await;
        loop {
            match sync_due_courses(&state).await {
                Ok(results) => {
                    for result in results {
                        let _ = app.emit("course-sync-updated", &result);
                        if !result.conflicts.is_empty() {
                            let _ = app
                                .notification()
                                .builder()
                                .title("American Grove · 课程同步需要选择")
                                .body(format!(
                                    "课程同步发现 {} 个冲突，请打开分级课程选择以外部文件夹或软件内容为准。",
                                    result.conflicts.len()
                                ))
                                .show();
                        }
                    }
                }
                Err(error) => {
                    eprintln!("[american-grove] course sync scan failed: {error}");
                }
            }
            if let Ok(level_results) = sync_due_level_folders(&state).await {
                for result in level_results {
                    let _ = app.emit("level-sync-updated", &result);
                    if !result.conflicts.is_empty() {
                        let _ = app
                            .notification()
                            .builder()
                            .title("American Grove · 分级目录需要选择")
                            .body(format!(
                                "分级同步发现 {} 个冲突，请打开分级目录选择以本地文件夹或软件内容为准。",
                                result.conflicts.len()
                            ))
                            .show();
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

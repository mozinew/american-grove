mod commands;
mod demo;
mod monitor;
mod runtime;

use std::sync::Arc;

use american_grove_core::db::course_sync::ensure_all_course_workspaces;
use american_grove_core::db::settings::{ensure_mcp_token, get_mcp_config};
use american_grove_core::db::{open_database, seed_dev_if_empty};
use american_grove_core::mcp::http_server::start_http_server;
use american_grove_core::mcp::stdio_server::run_stdio_server;
use american_grove_core::secrets::MacKeychain;
use american_grove_core::{default_database_path, ApiError, AppState};
use runtime::RuntimeStatus;
use tauri::{Manager, WindowEvent};

async fn initialize_state(app: &tauri::App) -> Result<AppState, ApiError> {
    let app_data = app.path().app_data_dir().map_err(|error| {
        ApiError::internal(format!("unable to resolve app data directory: {error}"))
    })?;
    std::fs::create_dir_all(&app_data)?;
    let database_path = app_data.join("american_grove.sqlite3");
    let pool = open_database(&database_path).await?;
    seed_dev_if_empty(&pool).await?;
    let secrets = Arc::new(MacKeychain);
    let token = ensure_mcp_token(secrets.as_ref())?;
    let state = AppState::new(pool, token, secrets);
    demo::install_demo_assets(&state, &app_data).await?;
    ensure_all_course_workspaces(&state, &app_data.join("library")).await?;
    Ok(state)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let state = tauri::async_runtime::block_on(initialize_state(app))?;
            app.manage(state.clone());
            let runtime_status = RuntimeStatus::default();
            app.manage(runtime_status.clone());

            monitor::configure_tray(app.handle())?;
            monitor::register_notification_actions(app.handle())?;

            if let Some(window) = app.get_webview_window("main") {
                let hidden_window = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = hidden_window.hide();
                    }
                });
            }

            let http_state = state.clone();
            let http_status = runtime_status.clone();
            tauri::async_runtime::spawn(async move {
                match get_mcp_config(&http_state).await {
                    Ok(config) => match start_http_server(http_state, config.port).await {
                        Ok(server) => {
                            http_status.set(
                                true,
                                format!("正在监听 127.0.0.1:{}（仅本机回环）", server.addr.port()),
                            );
                            // Dropping the handle would signal graceful shutdown, so keep it for the app lifetime.
                            let _server = server;
                            std::future::pending::<()>().await;
                        }
                        Err(error) => {
                            http_status.set(false, error.message);
                        }
                    },
                    Err(error) => {
                        http_status.set(false, error.message);
                    }
                }
            });

            monitor::spawn_due_monitor(app.handle().clone(), state.clone());
            monitor::spawn_course_sync_monitor(app.handle().clone(), state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::cmd_dashboard_overview,
            commands::cmd_course_tree,
            commands::cmd_get_lesson_detail,
            commands::cmd_import_path,
            commands::cmd_search_text,
            commands::cmd_ab_create,
            commands::cmd_ab_increment,
            commands::cmd_ab_delete,
            commands::cmd_set_lesson_completed,
            commands::cmd_create_series,
            commands::cmd_update_series,
            commands::cmd_delete_series,
            commands::cmd_create_level,
            commands::cmd_update_level,
            commands::cmd_delete_level,
            commands::cmd_create_lesson,
            commands::cmd_update_lesson,
            commands::cmd_delete_lesson,
            commands::cmd_update_level_details,
            commands::cmd_set_series_cover,
            commands::cmd_set_level_cover,
            commands::cmd_link_course_folder,
            commands::cmd_configure_auto_sync,
            commands::cmd_sync_course,
            commands::cmd_sync_conflicts,
            commands::cmd_resolve_sync_conflict,
            commands::cmd_add_files_to_level,
            commands::cmd_rename_course_asset,
            commands::cmd_bind_level_folder,
            commands::cmd_configure_level_auto_sync,
            commands::cmd_sync_level_folder,
            commands::cmd_level_sync_conflicts,
            commands::cmd_resolve_level_sync_conflict,
            commands::cmd_create_level_folder,
            commands::cmd_rename_level_folder,
            commands::cmd_add_files_to_level_folder,
            commands::cmd_ai_expand_card,
            commands::cmd_review_due,
            commands::cmd_review_list,
            commands::cmd_review_stats,
            commands::cmd_review_submit,
            commands::cmd_due_count,
            commands::cmd_forest_overview,
            commands::cmd_focus_start,
            commands::cmd_focus_complete,
            commands::cmd_forest_plant_tree,
            commands::cmd_settings_overview,
            commands::cmd_settings_save_llm,
            commands::cmd_settings_save_pomodoro,
            commands::cmd_backup_export,
            commands::cmd_backup_restore,
        ])
        .run(tauri::generate_context!())
        .expect("error while running American Grove");
}

/// Stdio MCP entry point embedded in the desktop executable. Invoked with
/// `american-grove --mcp-stdio`, it never creates a window and writes only
/// JSON-RPC frames to stdout.
pub fn run_stdio() -> Result<(), ApiError> {
    tauri::async_runtime::block_on(async {
        let database_path = default_database_path();
        let pool = open_database(&database_path).await?;
        seed_dev_if_empty(&pool).await?;
        let state = AppState::new(pool, String::new(), Arc::new(MacKeychain));
        if let Some(app_data) = database_path.parent() {
            demo::install_demo_assets(&state, app_data).await?;
        }
        run_stdio_server(&state).await
    })
}

use american_grove_core::ai::llm_client::{expand_and_upsert, ExpandCardInput};
use american_grove_core::db::backup::{export_snapshot, restore_snapshot, BackupInfo, RestoreInfo};
use american_grove_core::db::course_sync::{
    add_files_to_level, configure_auto_sync, create_series_in_library, link_course_folder,
    list_sync_conflicts, rename_course_asset, resolve_sync_conflict, set_level_cover,
    set_series_cover, sync_course, update_level_details, AddFilesToLevelInput, BatchUploadOutput,
    ConfigureAutoSyncInput, CourseSyncSettings, RenameAssetOutput, ResolveConflictInput,
    SyncConflictDto, SyncResult, UpdateLevelDetailsInput,
};
use american_grove_core::db::courses::{
    course_tree, create_ab_segment, create_lesson, create_level, dashboard_overview,
    delete_ab_segment, delete_lesson, delete_level, delete_series, get_lesson_detail,
    increment_ab_repeat, search_course_text, set_lesson_completed, update_lesson, update_level,
    update_series, AbSegmentDto, CreateAbSegmentInput, CreateLessonInput, CreateLevelInput,
    CreateSeriesInput, DashboardOverview, LessonDetailDto, LessonDto, SearchHitDto,
    SetLessonCompletedInput, UpdateLessonInput, UpdateLevelInput, UpdateSeriesInput,
};
use american_grove_core::db::forest::{
    complete_focus_transaction, forest_overview, plant_tree_transaction, start_focus_session,
    CompleteFocusInput, CompleteFocusOutput, ForestOverview, ForestTreeDto, PlantTreeInput,
    StartFocusInput, StartFocusOutput,
};
use american_grove_core::db::level_folders::{
    add_files_to_level_folder, bind_level_folder, configure_level_auto_sync, create_level_folder,
    list_level_conflicts, rename_level_folder, resolve_level_conflict, sync_level_folder,
    LevelFolderBinding, LevelSyncConflict, LevelSyncResult, LevelUploadOutput,
};
use american_grove_core::db::settings::{
    save_llm_settings, save_pomodoro_settings, settings_overview_with_status, LlmSettingsView,
    PomodoroConfig, SaveLlmSettingsInput, SettingsOverview,
};
use american_grove_core::db::sm2::{
    due_count, list_due_reviews, list_flashcards, review_stats, submit_review_transaction,
    FlashcardDto, ReviewStats, SubmitReviewInput, SubmitReviewOutput,
};
use american_grove_core::ingest::little_fox_importer::{
    import_source, ImportBatchOutput, ImportSourceInput,
};
use american_grove_core::{ApiError, AppState};
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::monitor;
use crate::runtime::RuntimeStatus;

#[derive(Debug, Clone, Deserialize)]
pub struct IdInput {
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportPathInput {
    pub source_path: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchInput {
    pub query: String,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DueInput {
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CardListInput {
    pub query: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BackupPathInput {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkFolderInput {
    pub series_id: i64,
    pub source_path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RenameAssetInput {
    pub asset_id: i64,
    pub new_name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoverInput {
    pub id: i64,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BindLevelFolderInput {
    pub level_id: i64,
    pub source_path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelAutoSyncInput {
    pub level_id: i64,
    pub auto_sync_enabled: bool,
    pub sync_interval_sec: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelFolderCreateInput {
    pub level_id: i64,
    pub parent_path: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelFolderRenameInput {
    pub level_id: i64,
    pub relative_path: String,
    pub new_name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelFolderUploadInput {
    pub level_id: i64,
    pub target_folder: String,
    pub file_paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelConflictResolveInput {
    pub conflict_id: i64,
    pub choice: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelIdInput {
    pub level_id: i64,
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    ApiError::internal(error.to_string())
}

#[tauri::command]
pub async fn cmd_dashboard_overview(
    state: tauri::State<'_, AppState>,
) -> Result<DashboardOverview, ApiError> {
    dashboard_overview(&state).await
}

#[tauri::command]
pub async fn cmd_course_tree(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<american_grove_core::db::courses::SeriesDto>, ApiError> {
    course_tree(&state).await
}

#[tauri::command]
pub async fn cmd_get_lesson_detail(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<LessonDetailDto, ApiError> {
    get_lesson_detail(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_import_path(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: ImportPathInput,
) -> Result<ImportBatchOutput, ApiError> {
    let app_data = app.path().app_data_dir().map_err(internal)?;
    import_source(
        &state,
        ImportSourceInput {
            source_path: input.source_path,
            title: input.title,
        },
        &app_data.join("library"),
    )
    .await
}

#[tauri::command]
pub async fn cmd_search_text(
    state: tauri::State<'_, AppState>,
    input: SearchInput,
) -> Result<Vec<SearchHitDto>, ApiError> {
    search_course_text(&state, &input.query, input.limit.unwrap_or(24)).await
}

#[tauri::command]
pub async fn cmd_ab_create(
    state: tauri::State<'_, AppState>,
    input: CreateAbSegmentInput,
) -> Result<AbSegmentDto, ApiError> {
    create_ab_segment(&state, input).await
}

#[tauri::command]
pub async fn cmd_ab_increment(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<i64, ApiError> {
    increment_ab_repeat(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_ab_delete(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<(), ApiError> {
    delete_ab_segment(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_set_lesson_completed(
    state: tauri::State<'_, AppState>,
    input: SetLessonCompletedInput,
) -> Result<LessonDto, ApiError> {
    set_lesson_completed(&state, input).await
}

#[tauri::command]
pub async fn cmd_create_series(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: CreateSeriesInput,
) -> Result<i64, ApiError> {
    let library_root = app.path().app_data_dir().map_err(internal)?.join("library");
    create_series_in_library(&state, input, &library_root).await
}

#[tauri::command]
pub async fn cmd_update_series(
    state: tauri::State<'_, AppState>,
    input: UpdateSeriesInput,
) -> Result<(), ApiError> {
    update_series(&state, input).await
}

#[tauri::command]
pub async fn cmd_delete_series(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<(), ApiError> {
    delete_series(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_create_level(
    state: tauri::State<'_, AppState>,
    input: CreateLevelInput,
) -> Result<i64, ApiError> {
    create_level(&state, input).await
}

#[tauri::command]
pub async fn cmd_update_level(
    state: tauri::State<'_, AppState>,
    input: UpdateLevelInput,
) -> Result<(), ApiError> {
    update_level(&state, input).await
}

#[tauri::command]
pub async fn cmd_delete_level(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<(), ApiError> {
    delete_level(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_create_lesson(
    state: tauri::State<'_, AppState>,
    input: CreateLessonInput,
) -> Result<i64, ApiError> {
    create_lesson(&state, input).await
}

#[tauri::command]
pub async fn cmd_update_lesson(
    state: tauri::State<'_, AppState>,
    input: UpdateLessonInput,
) -> Result<(), ApiError> {
    update_lesson(&state, input).await
}

#[tauri::command]
pub async fn cmd_delete_lesson(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<(), ApiError> {
    delete_lesson(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_update_level_details(
    state: tauri::State<'_, AppState>,
    input: UpdateLevelDetailsInput,
) -> Result<(), ApiError> {
    update_level_details(&state, input).await
}

#[tauri::command]
pub async fn cmd_set_series_cover(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: CoverInput,
) -> Result<Option<String>, ApiError> {
    let app_data = app.path().app_data_dir().map_err(internal)?;
    set_series_cover(&state, input.id, input.source_path.as_deref(), &app_data).await
}

#[tauri::command]
pub async fn cmd_set_level_cover(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: CoverInput,
) -> Result<Option<String>, ApiError> {
    let app_data = app.path().app_data_dir().map_err(internal)?;
    set_level_cover(&state, input.id, input.source_path.as_deref(), &app_data).await
}

#[tauri::command]
pub async fn cmd_link_course_folder(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: LinkFolderInput,
) -> Result<CourseSyncSettings, ApiError> {
    let library_root = app.path().app_data_dir().map_err(internal)?.join("library");
    link_course_folder(&state, input.series_id, &input.source_path, &library_root).await
}

#[tauri::command]
pub async fn cmd_configure_auto_sync(
    state: tauri::State<'_, AppState>,
    input: ConfigureAutoSyncInput,
) -> Result<CourseSyncSettings, ApiError> {
    configure_auto_sync(&state, input).await
}

#[tauri::command]
pub async fn cmd_sync_course(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<SyncResult, ApiError> {
    sync_course(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_sync_conflicts(
    state: tauri::State<'_, AppState>,
    input: IdInput,
) -> Result<Vec<SyncConflictDto>, ApiError> {
    list_sync_conflicts(&state, input.id).await
}

#[tauri::command]
pub async fn cmd_resolve_sync_conflict(
    state: tauri::State<'_, AppState>,
    input: ResolveConflictInput,
) -> Result<Vec<SyncConflictDto>, ApiError> {
    resolve_sync_conflict(&state, input).await
}

#[tauri::command]
pub async fn cmd_add_files_to_level(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: AddFilesToLevelInput,
) -> Result<BatchUploadOutput, ApiError> {
    let library_root = app.path().app_data_dir().map_err(internal)?.join("library");
    add_files_to_level(&state, input, &library_root).await
}

#[tauri::command]
pub async fn cmd_rename_course_asset(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: RenameAssetInput,
) -> Result<RenameAssetOutput, ApiError> {
    let library_root = app.path().app_data_dir().map_err(internal)?.join("library");
    rename_course_asset(&state, input.asset_id, &input.new_name, &library_root).await
}

#[tauri::command]
pub async fn cmd_bind_level_folder(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: BindLevelFolderInput,
) -> Result<LevelFolderBinding, ApiError> {
    let library_root = app.path().app_data_dir().map_err(internal)?.join("library");
    bind_level_folder(&state, input.level_id, &input.source_path, &library_root).await
}

#[tauri::command]
pub async fn cmd_configure_level_auto_sync(
    state: tauri::State<'_, AppState>,
    input: LevelAutoSyncInput,
) -> Result<LevelFolderBinding, ApiError> {
    configure_level_auto_sync(
        &state,
        input.level_id,
        input.auto_sync_enabled,
        input.sync_interval_sec,
    )
    .await
}

#[tauri::command]
pub async fn cmd_sync_level_folder(
    state: tauri::State<'_, AppState>,
    input: LevelIdInput,
) -> Result<LevelSyncResult, ApiError> {
    sync_level_folder(&state, input.level_id).await
}

#[tauri::command]
pub async fn cmd_level_sync_conflicts(
    state: tauri::State<'_, AppState>,
    input: LevelIdInput,
) -> Result<Vec<LevelSyncConflict>, ApiError> {
    list_level_conflicts(&state, input.level_id).await
}

#[tauri::command]
pub async fn cmd_resolve_level_sync_conflict(
    state: tauri::State<'_, AppState>,
    input: LevelConflictResolveInput,
) -> Result<Vec<LevelSyncConflict>, ApiError> {
    resolve_level_conflict(&state, input.conflict_id, &input.choice).await
}

#[tauri::command]
pub async fn cmd_create_level_folder(
    state: tauri::State<'_, AppState>,
    input: LevelFolderCreateInput,
) -> Result<String, ApiError> {
    create_level_folder(&state, input.level_id, &input.parent_path, &input.name).await
}

#[tauri::command]
pub async fn cmd_rename_level_folder(
    state: tauri::State<'_, AppState>,
    input: LevelFolderRenameInput,
) -> Result<String, ApiError> {
    rename_level_folder(
        &state,
        input.level_id,
        &input.relative_path,
        &input.new_name,
    )
    .await
}

#[tauri::command]
pub async fn cmd_add_files_to_level_folder(
    state: tauri::State<'_, AppState>,
    input: LevelFolderUploadInput,
) -> Result<LevelUploadOutput, ApiError> {
    add_files_to_level_folder(
        &state,
        input.level_id,
        &input.target_folder,
        &input.file_paths,
    )
    .await
}

#[tauri::command]
pub async fn cmd_ai_expand_card(
    state: tauri::State<'_, AppState>,
    input: ExpandCardInput,
) -> Result<american_grove_core::ai::llm_client::ExpandCardOutput, ApiError> {
    expand_and_upsert(&state, input).await
}

#[tauri::command]
pub async fn cmd_review_due(
    state: tauri::State<'_, AppState>,
    input: DueInput,
) -> Result<Vec<FlashcardDto>, ApiError> {
    list_due_reviews(&state, input.limit.unwrap_or(100), None).await
}

#[tauri::command]
pub async fn cmd_review_list(
    state: tauri::State<'_, AppState>,
    input: CardListInput,
) -> Result<Vec<FlashcardDto>, ApiError> {
    list_flashcards(&state, input.query.as_deref()).await
}

#[tauri::command]
pub async fn cmd_review_stats(state: tauri::State<'_, AppState>) -> Result<ReviewStats, ApiError> {
    review_stats(&state).await
}

#[tauri::command]
pub async fn cmd_review_submit(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: SubmitReviewInput,
) -> Result<SubmitReviewOutput, ApiError> {
    let output = submit_review_transaction(&state, input).await?;
    monitor::refresh_tray_badge(&app, &state).await;
    Ok(output)
}

#[tauri::command]
pub async fn cmd_due_count(state: tauri::State<'_, AppState>) -> Result<i64, ApiError> {
    due_count(&state, None).await
}

#[tauri::command]
pub async fn cmd_forest_overview(
    state: tauri::State<'_, AppState>,
) -> Result<ForestOverview, ApiError> {
    forest_overview(&state).await
}

#[tauri::command]
pub async fn cmd_focus_start(
    state: tauri::State<'_, AppState>,
    input: StartFocusInput,
) -> Result<StartFocusOutput, ApiError> {
    start_focus_session(&state, input).await
}

#[tauri::command]
pub async fn cmd_focus_complete(
    state: tauri::State<'_, AppState>,
    input: CompleteFocusInput,
) -> Result<CompleteFocusOutput, ApiError> {
    complete_focus_transaction(&state, input).await
}

#[tauri::command]
pub async fn cmd_forest_plant_tree(
    state: tauri::State<'_, AppState>,
    input: PlantTreeInput,
) -> Result<ForestTreeDto, ApiError> {
    plant_tree_transaction(&state, input).await
}

#[tauri::command]
pub async fn cmd_settings_overview(
    state: tauri::State<'_, AppState>,
    runtime: tauri::State<'_, RuntimeStatus>,
) -> Result<SettingsOverview, ApiError> {
    let current = runtime.get();
    settings_overview_with_status(&state, current.running, &current.status_message).await
}

#[tauri::command]
pub async fn cmd_settings_save_llm(
    state: tauri::State<'_, AppState>,
    input: SaveLlmSettingsInput,
) -> Result<LlmSettingsView, ApiError> {
    save_llm_settings(&state, input).await
}

#[tauri::command]
pub async fn cmd_settings_save_pomodoro(
    state: tauri::State<'_, AppState>,
    input: PomodoroConfig,
) -> Result<PomodoroConfig, ApiError> {
    save_pomodoro_settings(&state, input).await
}

#[tauri::command]
pub async fn cmd_backup_export(
    state: tauri::State<'_, AppState>,
    input: BackupPathInput,
) -> Result<BackupInfo, ApiError> {
    export_snapshot(&state, &input.path).await
}

#[tauri::command]
pub async fn cmd_backup_restore(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    input: BackupPathInput,
) -> Result<RestoreInfo, ApiError> {
    let result = restore_snapshot(&state, &input.path).await?;
    monitor::refresh_tray_badge(&app, &state).await;
    Ok(result)
}

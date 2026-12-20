export type ViewName = "home" | "courses" | "lesson" | "review" | "library" | "forest" | "settings";
export type EntryType = "word" | "phrase" | "slang";

export interface ExampleItem { en: string; zh: string; scene?: string; pronunciation_tip?: string }
export interface AiPayload {
  term?: string;
  entry_type?: string;
  phonetic_us?: string;
  register?: string;
  parts_of_speech?: string[];
  meanings_en?: string[];
  meanings_zh?: string[];
  roots_affixes?: { morpheme: string; role: string; meaning: string }[];
  idiom_note?: string | null;
  collocations?: { phrase: string; zh: string }[];
  related_terms?: { term: string; relation: string; zh: string }[];
  examples?: ExampleItem[];
  media_hints?: { image_search_query?: string; video_study_prompt?: string };
}

export interface ReviewStats { due_count: number; total_cards: number; reviewed_today: number; mastered_cards: number; total_reviews: number }
export interface AssetFileDto { id: number; file_name: string; asset_type: string; relative_path: string | null; size_bytes: number; origin: string }
export interface LevelFolderNode { name: string; relative_path: string; directories: LevelFolderNode[]; files: AssetFileDto[] }
export interface LessonDto { id: number; level_id: number; title: string; summary: string | null; duration_ms: number; sort_order: number; is_completed: boolean; asset_count: number; files: AssetFileDto[] }
export interface LevelDto { id: number; series_id: number; level_code: string; title: string; description: string | null; cover_path: string | null; sort_order: number; lessons: LessonDto[]; external_root: string | null; managed_root: string | null; auto_sync_enabled: boolean; sync_interval_sec: number; last_sync_at: number | null; last_sync_status: string | null; last_sync_message: string | null; conflict_count: number; folder_tree: LevelFolderNode | null }
export interface SeriesDto { id: number; title: string; source_type: string; description: string | null; cover_path: string | null; created_at: number; updated_at: number; levels: LevelDto[]; lesson_count: number; completed_count: number; sync_root: string | null; managed_root: string | null; auto_sync_enabled: boolean; sync_interval_sec: number; last_sync_at: number | null; last_sync_status: string | null; last_sync_message: string | null; conflict_count: number }
export interface AssetDto { id: number; lesson_id: number; asset_type: "video" | "audio" | "subtitle" | "docx" | "pdf" | "text"; file_path: string; extracted_text: string | null; duration_ms: number | null; created_at: number; file_name: string; relative_path: string | null; size_bytes: number; origin: string }
export interface AbSegmentDto { id: number; asset_id: number; label: string | null; start_ms: number; end_ms: number; repeat_count: number; created_at: number }
export interface LessonDetailDto { lesson: LessonDto; level_id: number; level_title: string; series_id: number; series_title: string; assets: AssetDto[]; segments: AbSegmentDto[] }
export interface SearchHitDto { asset_id: number; lesson_id: number; lesson_title: string; level_title: string; series_title: string; asset_type: string; extracted_text: string; snippet: string }
export interface ContinueLessonDto { lesson_id: number; lesson_title: string; level_title: string; series_title: string; is_completed: boolean }
export interface DashboardOverview { review: ReviewStats; total_series: number; total_lessons: number; completed_lessons: number; growing_tree: ForestTreeDto | null; history_trees: number; active_session: ActiveFocusSessionDto | null; continue_lesson: ContinueLessonDto | null }

export interface FlashcardDto {
  id: number; lesson_id: number | null; lesson_title: string | null; entry_type: EntryType; term: string;
  phonetic_us: string | null; pos_summary: string | null; payload: AiPayload; source_context: string | null;
  ease_factor: number; interval_days: number; repetitions: number; lapses: number; due_at: number;
  last_reviewed_at: number | null; created_at: number; updated_at: number;
}
export interface SubmitReviewOutput { card_id: number; quality: number; ease_factor: number; interval_days: number; repetitions: number; lapses: number; due_at: number }

export interface ForestTreeDto { id: number; species_id: string; name_zh: string; name_en: string; title_badge: string; status: "growing" | "mature"; energy_current: number; energy_required: number; pomodoro_count: number; planted_at: number; matured_at: number | null }
export interface TreeSpeciesDto { id: string; name_zh: string; name_en: string; energy_required: number; title_badge: string; sort_order: number }
export interface ActiveFocusSessionDto { session_id: number; tree_id: number; lesson_id: number | null; duration_sec: number; started_at: number }
export interface ForestOverview { species: TreeSpeciesDto[]; growing: ForestTreeDto | null; history: ForestTreeDto[]; active_session: ActiveFocusSessionDto | null }
export interface CompleteFocusOutput { session_id: number; tree_id: number; species_id: string; base_energy: number; bonus_energy: number; total_granted: number; reviews_in_window: number; ab_segments_in_window: number; energy_current: number; energy_required: number; tree_status: string; newly_matured: boolean; overflow_energy: number; title_badge: string }

export interface LlmSettingsView { base_url: string; model: string; has_api_key: boolean; key_source: string | null }
export interface McpSettingsView { transport: string; host: string; port: number; url: string; bearer_token: string; running: boolean; status_message: string }
export interface PomodoroConfig { work_sec: number; short_break_sec: number; reminder_interval_min: number }
export interface SettingsOverview { llm: LlmSettingsView; mcp: McpSettingsView; pomodoro: PomodoroConfig }
export interface ImportBatchOutput { import_root: string; series: { series_id: number; title: string; levels_created: number; lessons_created: number; assets_created: number; extracted_assets: number }[]; total_levels: number; total_lessons: number; total_assets: number }
export interface ExpandCardOutput { card_id: number; created: boolean; merged_contexts: number; payload: AiPayload }
export interface BackupInfo { path: string; size_bytes: number; exported_at: number }
export interface RestoreInfo { path: string; tables_restored: number; restored_at: number }
export interface SyncConflictDto { id: number; series_id: number; relative_path: string; kind: string; external_exists: boolean; managed_exists: boolean; external_checksum: string | null; managed_checksum: string | null; external_size: number; managed_size: number; external_mtime: number | null; managed_mtime: number | null; created_at: number }
export interface SyncResult { series_id: number; status: string; added: number; updated: number; deleted: number; renamed: number; pushed: number; pulled: number; conflicts: SyncConflictDto[]; synced_at: number; message: string }
export interface CourseSyncSettings { series_id: number; sync_root: string | null; managed_root: string | null; auto_sync_enabled: boolean; sync_interval_sec: number; last_sync_at: number | null; last_sync_status: string | null; last_sync_message: string | null }
export interface BatchUploadOutput { series_id: number; lesson_ids: number[]; lessons_created: number[]; files_added: number; sync_recommended: boolean }
export interface RenameAssetOutput { asset_id: number; series_id: number; file_name: string; relative_path: string; written_to_source: boolean }
export interface LevelFolderBinding { level_id: number; series_id: number; external_root: string; managed_root: string; auto_sync_enabled: boolean; sync_interval_sec: number; last_sync_at: number | null; last_sync_status: string | null; last_sync_message: string | null }
export interface LevelSyncConflict { id: number; level_id: number; relative_path: string; kind: string; external_exists: boolean; managed_exists: boolean; external_checksum: string | null; managed_checksum: string | null; external_size: number; managed_size: number; created_at: number }
export interface LevelSyncResult { level_id: number; status: string; added: number; updated: number; deleted: number; renamed: number; pushed: number; pulled: number; conflicts: LevelSyncConflict[]; synced_at: number; message: string }
export interface LevelUploadOutput { level_id: number; files_added: number; target_folder: string; sync_recommended: boolean }

export interface ApiErrorShape { code: string; message: string; retryable?: boolean; details?: unknown }

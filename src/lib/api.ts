import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { mockCall } from "./mock";
import type {
  ActiveFocusSessionDto, ApiErrorShape, AssetDto, BackupInfo, CompleteFocusOutput, DashboardOverview, ExpandCardOutput,
  FlashcardDto, ForestOverview, ForestTreeDto, ImportBatchOutput, LessonDetailDto, LessonDto, RestoreInfo, ReviewStats,
  SearchHitDto, SeriesDto, SettingsOverview, SubmitReviewOutput, TreeSpeciesDto, EntryType,
} from "../types";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function toApiError(error: unknown): ApiErrorShape {
  if (typeof error === "string") return { code: "ERR_INTERNAL", message: error };
  if (error && typeof error === "object") {
    const record = error as Record<string, unknown>;
    if (typeof record.message === "string") {
      return { code: String(record.code ?? "ERR_INTERNAL"), message: record.message, retryable: Boolean(record.retryable), details: record.details };
    }
  }
  return { code: "ERR_INTERNAL", message: "发生了未知错误，请重试。" };
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) return mockCall<T>(command, args);
  return invoke<T>(command, args);
}

export const api = {
  overview: () => call<DashboardOverview>("cmd_dashboard_overview"),
  courses: () => call<SeriesDto[]>("cmd_course_tree"),
  lesson: (id: number) => call<LessonDetailDto>("cmd_get_lesson_detail", { input: { id } }),
  importPath: (sourcePath: string, title?: string) => call<ImportBatchOutput>("cmd_import_path", { input: { source_path: sourcePath, title: title ?? null } }),
  search: (query: string, limit = 24) => call<SearchHitDto[]>("cmd_search_text", { input: { query, limit } }),
  setLessonCompleted: (lessonId: number, completed: boolean) => call<LessonDto>("cmd_set_lesson_completed", { input: { lesson_id: lessonId, completed } }),
  deleteSeries: (id: number) => call<void>("cmd_delete_series", { input: { id } }),
  deleteLesson: (id: number) => call<void>("cmd_delete_lesson", { input: { id } }),
  abCreate: (assetId: number, startMs: number, endMs: number, label?: string) => call("cmd_ab_create", { input: { asset_id: assetId, start_ms: startMs, end_ms: endMs, label: label ?? null } }) as Promise<import("../types").AbSegmentDto>,
  abIncrement: (id: number) => call<number>("cmd_ab_increment", { input: { id } }),
  abDelete: (id: number) => call<void>("cmd_ab_delete", { input: { id } }),
  expandCard: (term: string, entryType: EntryType, context: string | null, lessonId: number | null) => call<ExpandCardOutput>("cmd_ai_expand_card", { input: { term, entry_type: entryType, context, lesson_id: lessonId } }),
  due: (limit = 100) => call<FlashcardDto[]>("cmd_review_due", { input: { limit } }),
  cards: (query?: string) => call<FlashcardDto[]>("cmd_review_list", { input: { query: query ?? null } }),
  stats: () => call<ReviewStats>("cmd_review_stats"),
  submitReview: (cardId: number, quality: number, responseMs: number | null) => call<SubmitReviewOutput>("cmd_review_submit", { input: { card_id: cardId, quality, review_mode: "app", response_ms: responseMs } }),
  dueCount: () => call<number>("cmd_due_count"),
  forest: () => call<ForestOverview>("cmd_forest_overview"),
  focusStart: (treeId: number, lessonId: number | null, durationSec: number) => call<{ session_id: number; tree_id: number; started_at: number }>("cmd_focus_start", { input: { tree_id: treeId, lesson_id: lessonId, duration_sec: durationSec } }),
  focusComplete: (sessionId: number) => call<CompleteFocusOutput>("cmd_focus_complete", { input: { session_id: sessionId } }),
  plantTree: (speciesId: string, linkedSeriesId: number | null = null) => call<ForestTreeDto>("cmd_forest_plant_tree", { input: { species_id: speciesId, linked_series_id: linkedSeriesId } }),
  settings: () => call<SettingsOverview>("cmd_settings_overview"),
  saveLlm: (baseUrl: string, model: string, apiKey?: string, clearApiKey = false) => call("cmd_settings_save_llm", { input: { base_url: baseUrl, model, api_key: apiKey ?? null, clear_api_key: clearApiKey } }) as Promise<SettingsOverview["llm"]>,
  savePomodoro: (workSec: number, shortBreakSec: number) => call("cmd_settings_save_pomodoro", { input: { work_sec: workSec, short_break_sec: shortBreakSec, reminder_interval_min: 10 } }),
  exportBackup: (path: string) => call<BackupInfo>("cmd_backup_export", { input: { path } }),
  restoreBackup: (path: string) => call<RestoreInfo>("cmd_backup_restore", { input: { path } }),
};

export function mediaUrl(path: string): string {
  return isTauri() ? convertFileSrc(path) : path;
}

export function formatDate(timestamp: number, options?: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat("zh-CN", options ?? { month: "short", day: "numeric" }).format(new Date(timestamp * 1000));
}

export function formatDuration(seconds: number): string {
  const safe = Math.max(0, Math.round(seconds));
  return `${Math.floor(safe / 60).toString().padStart(2, "0")}:${(safe % 60).toString().padStart(2, "0")}`;
}

export function formatMs(ms: number): string {
  const safe = Math.max(0, Math.round(ms));
  const minutes = Math.floor(safe / 60000);
  const seconds = Math.floor((safe % 60000) / 1000);
  const tenths = Math.floor((safe % 1000) / 100);
  return `${minutes}:${seconds.toString().padStart(2, "0")}.${tenths}`;
}

export function relativeDue(timestamp: number): string {
  const diff = timestamp - Math.floor(Date.now() / 1000);
  if (diff <= 0) return "现在到期";
  if (diff < 3600) return `${Math.ceil(diff / 60)} 分钟后`;
  if (diff < 86400) return `${Math.round(diff / 3600)} 小时后`;
  return `${Math.round(diff / 86400)} 天后`;
}

export function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 6) return "夜深了";
  if (hour < 12) return "早上好";
  if (hour < 18) return "下午好";
  return "晚上好";
}

export const assetTypeLabel: Record<string, string> = { video: "视频", audio: "音频", subtitle: "字幕", pdf: "PDF", docx: "Word", text: "文本" };

export const speciesStyle: Record<string, { from: string; via: string; to: string; accent: string }> = {
  sakura: { from: "#F5B7BE", via: "#E88B99", to: "#B64E68", accent: "#FFE8EB" },
  birch: { from: "#D9E6D2", via: "#9FC5A4", to: "#4F8665", accent: "#EDF6E8" },
  ginkgo: { from: "#F7D77A", via: "#E4A941", to: "#A66B24", accent: "#FFF2C7" },
  oak: { from: "#AACB94", via: "#5E9A62", to: "#28603B", accent: "#E3F0DA" },
  sequoia: { from: "#8CB9A0", via: "#3D7D5C", to: "#184431", accent: "#D4EBE0" },
};

export type { AssetDto, ActiveFocusSessionDto, TreeSpeciesDto };

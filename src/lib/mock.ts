import type { AssetDto, DashboardOverview, FlashcardDto, ForestOverview, LessonDetailDto, SeriesDto, SettingsOverview, ViewName } from "../types";

const now = Math.floor(Date.now() / 1000);
const sample = "/src-tauri/resources/samples";

const payload = (term: string, phonetic: string, zh: string[], examples: string[][], extra: Record<string, unknown> = {}) => ({
  term, entry_type: "phrase", phonetic_us: phonetic, register: "casual", parts_of_speech: ["idiom"],
  meanings_en: ["A natural everyday American English expression."], meanings_zh: zh,
  roots_affixes: [], idiom_note: "固定口语搭配，重点听连读、重音与说话人的语气。", collocations: [], related_terms: [],
  examples: examples.map(([en, scene, tip], index) => ({ en, zh: zh[index] ?? zh[0], scene, pronunciation_tip: tip })),
  media_hints: { image_search_query: term + " everyday situation", video_study_prompt: "Listen once for the feeling, then shadow the stress and linking." }, ...extra,
});

const makeCard = (id: number, term: string, type: "word" | "phrase", phonetic: string, zh: string[], context: string, dueOffset: number, data: ReturnType<typeof payload>, extra: Partial<FlashcardDto> = {}): FlashcardDto => ({
  id, lesson_id: 3, lesson_title: "Ep.03 Cutting Some Slack", entry_type: type, term, phonetic_us: phonetic,
  pos_summary: type === "word" ? "n. / v." : "idiom", payload: data, source_context: context,
  ease_factor: 2.6, interval_days: 1, repetitions: 1, lapses: 0, due_at: now + dueOffset, last_reviewed_at: now - 86400, created_at: now - 172800, updated_at: now - 86400, ...extra,
});

export const mockCards: FlashcardDto[] = [
  makeCard(1, "cut someone some slack", "phrase", "/kʌt ˈsʌmwʌn sʌm slæk/", ["对某人网开一面", "表示宽容，不过分苛责"], "Ep.03 Cutting Some Slack || He had a rough week, so cut him some slack.", -3600, payload("cut someone some slack", "/kʌt ˈsʌmwʌn sʌm slæk/", ["对某人网开一面", "别对某人太苛刻"], [["He had a rough week, so cut him some slack.", "日常口语 · 职场同理心", "cut + him 连读；slack 重读"], ["Come on, cut her some slack—she is still learning.", "casual", "some 弱读为 /səm/"]], { collocations: [{ phrase: "cut him some slack", zh: "放他一马" }, { phrase: "cut me some slack", zh: "对我宽容一点" }], related_terms: [{ term: "go easy on someone", relation: "synonym", zh: "对某人温和些" }, { term: "jump the gun", relation: "related", zh: "操之过急" }] })),
  makeCard(2, "my bad", "phrase", "/maɪ bæd/", ["我的错", "抱歉，是我不好"], "Ep.02 Running Late", -120, payload("my bad", "/maɪ bæd/", ["我的错", "抱歉（轻松口语）"], [["Oh, my bad—I grabbed the wrong mug.", "casual · 轻松道歉", "my + bad 自然连读，语气轻快"]], { idiom_note: "20 世纪后期美国俚语，用很轻松的方式承认小失误，不适合正式致歉。" })),
  makeCard(3, "huddle", "word", "/ˈhʌdl/", ["快速短会", "挤在一起"], "Ep.01 Morning Huddle", 432000, payload("huddle", "/ˈhʌdl/", ["短会", "挤在一起"], [["Let us have a quick five-minute huddle before the shift.", "workplace", "美音 /t/ 在非重读位置常变成闪音"]], { entry_type: "word", parts_of_speech: ["n.", "v."], register: "workplace", roots_affixes: [{ morpheme: "huddle", role: "root", meaning: "to crowd closely together" }], idiom_note: null }), { pos_summary: "n. / v.", ease_factor: 2.5, interval_days: 6, repetitions: 2, due_at: now + 432000 }),
];

export const mockSeries: SeriesDto[] = [{
  id: 1, title: "Little Fox Daily US (Offline Sample)", source_type: "little_fox", description: "本地联调样本：分级故事与日常美语听力", cover_path: null, created_at: now - 864000, updated_at: now - 3600, lesson_count: 3, completed_count: 1,
  sync_root: "/home/builder/Documents/Little Fox Daily US", managed_root: "/home/builder/Library/Application Support/com.americangrove.grove/library/courses/series-1", auto_sync_enabled: true, sync_interval_sec: 900, last_sync_at: now - 120, last_sync_status: "success", last_sync_message: "同步完成：新增 0，更新 0，删除 0，重命名 0", conflict_count: 0,
  levels: [
    { id: 1, series_id: 1, level_code: "L1", title: "Level 1 - Everyday Greetings", description: "每天开口的第一步：问候、回应与自然连读。", cover_path: null, sort_order: 1, external_root: "/home/builder/Documents/Little Fox/Level 1", managed_root: "/home/builder/Library/levels/level-1", auto_sync_enabled: true, sync_interval_sec: 900, last_sync_at: now - 100, last_sync_status: "success", last_sync_message: "分级同步完成：新增 0，更新 0，删除 0，推送 0，拉取 0", conflict_count: 0, folder_tree: { name: "", relative_path: "", files: [], directories: [{ name: "Morning Huddle", relative_path: "Morning Huddle", files: [], directories: [{ name: "Audio", relative_path: "Morning Huddle/Audio", files: [{ id: 1, file_name: "ep01.wav", asset_type: "audio", relative_path: "Morning Huddle/Audio/ep01.wav", size_bytes: 385000, origin: "external" }], directories: [] }, { name: "Text", relative_path: "Morning Huddle/Text", files: [{ id: 2, file_name: "ep01.srt", asset_type: "subtitle", relative_path: "Morning Huddle/Text/ep01.srt", size_bytes: 245, origin: "external" }], directories: [] }] }, { name: "Running Late", relative_path: "Running Late", files: [], directories: [{ name: "Audio", relative_path: "Running Late/Audio", files: [], directories: [] }] }] }, lessons: [
      { id: 1, level_id: 1, title: "Ep.01 Morning Huddle", summary: "日常打招呼与连读", duration_ms: 8838, sort_order: 1, is_completed: true, asset_count: 2, files: [{ id: 1, file_name: "ep01.wav", asset_type: "audio", relative_path: "L1/Ep.01 Morning Huddle/ep01.wav", size_bytes: 385000, origin: "import" }, { id: 2, file_name: "ep01.srt", asset_type: "subtitle", relative_path: "L1/Ep.01 Morning Huddle/ep01.srt", size_bytes: 245, origin: "import" }] },
      { id: 2, level_id: 1, title: "Ep.02 Running Late", summary: "迟到致歉与口语缓冲", duration_ms: 0, sort_order: 2, is_completed: false, asset_count: 0, files: [] },
    ] },
    { id: 2, series_id: 1, level_code: "L2", title: "Level 2 - Coffee Shop & Work", description: "咖啡店与职场里的高频习语。", cover_path: null, sort_order: 2, external_root: null, managed_root: null, auto_sync_enabled: false, sync_interval_sec: 900, last_sync_at: null, last_sync_status: null, last_sync_message: null, conflict_count: 0, folder_tree: null, lessons: [
      { id: 3, level_id: 2, title: "Ep.03 Cutting Some Slack", summary: "职场与生活宽容表达", duration_ms: 5785, sort_order: 1, is_completed: false, asset_count: 3, files: [{ id: 3, file_name: "ep03.wav", asset_type: "audio", relative_path: "L2/Ep.03 Cutting Some Slack/ep03.wav", size_bytes: 253000, origin: "import" }, { id: 4, file_name: "ep03_notes.docx", asset_type: "docx", relative_path: "L2/Ep.03 Cutting Some Slack/ep03_notes.docx", size_bytes: 3600, origin: "import" }, { id: 5, file_name: "ep03.srt", asset_type: "subtitle", relative_path: "L2/Ep.03 Cutting Some Slack/ep03.srt", size_bytes: 226, origin: "import" }] },
    ] },
  ],
}];

export const mockAssets: AssetDto[] = [
  { id: 1, lesson_id: 1, asset_type: "audio", file_path: sample + "/ep01.wav", extracted_text: null, duration_ms: 8838, created_at: now, file_name: "ep01.wav", relative_path: "L1/Ep.01 Morning Huddle/ep01.wav", size_bytes: 385000, origin: "import" },
  { id: 2, lesson_id: 1, asset_type: "subtitle", file_path: sample + "/ep01.srt", extracted_text: "Hey, no worries. Take your time. We are just having a quick morning huddle before the day starts. Grab a coffee, and let us talk through the plan.", duration_ms: 8838, created_at: now, file_name: "ep01.srt", relative_path: "L1/Ep.01 Morning Huddle/ep01.srt", size_bytes: 245, origin: "import" },
  { id: 3, lesson_id: 3, asset_type: "audio", file_path: sample + "/ep03.wav", extracted_text: null, duration_ms: 5785, created_at: now, file_name: "ep03.wav", relative_path: "L2/Ep.03 Cutting Some Slack/ep03.wav", size_bytes: 253000, origin: "import" },
  { id: 4, lesson_id: 3, asset_type: "docx", file_path: sample + "/ep03_notes.docx", extracted_text: "Cut someone some slack\n\nTo cut someone some slack means to not judge someone too harshly, especially when they have had a difficult week.\n\nExample: He had a rough week, so cut him some slack.\n\nRelated expression: jump the gun - to act too soon before you know all the facts.", duration_ms: null, created_at: now, file_name: "ep03_notes.docx", relative_path: "L2/Ep.03 Cutting Some Slack/ep03_notes.docx", size_bytes: 3600, origin: "import" },
  { id: 5, lesson_id: 3, asset_type: "subtitle", file_path: sample + "/ep03.srt", extracted_text: "Hey, he had a rough week. So cut him some slack. Do not jump the gun or judge him too harshly.", duration_ms: 5785, created_at: now, file_name: "ep03.srt", relative_path: "L2/Ep.03 Cutting Some Slack/ep03.srt", size_bytes: 226, origin: "import" },
];

const state: { cards: FlashcardDto[]; reviewedToday: number; forest: ForestOverview; settings: SettingsOverview } = {
  cards: mockCards.map((card) => ({ ...card, payload: { ...card.payload }, source_context: card.source_context })),
  reviewedToday: 5,
  forest: {
    species: [
      { id: "sakura", name_zh: "樱花树", name_en: "Sakura", energy_required: 100, title_badge: "初露锋芒", sort_order: 1 },
      { id: "birch", name_zh: "白桦树", name_en: "Birch", energy_required: 500, title_badge: "稳步扎根", sort_order: 2 },
      { id: "ginkgo", name_zh: "银杏树", name_en: "Ginkgo", energy_required: 1500, title_badge: "渐入佳境", sort_order: 3 },
      { id: "oak", name_zh: "橡树", name_en: "Oak", energy_required: 4000, title_badge: "枝繁叶茂", sort_order: 4 },
      { id: "sequoia", name_zh: "北美红杉", name_en: "Sequoia", energy_required: 10000, title_badge: "参天大树", sort_order: 5 },
    ],
    growing: { id: 2, species_id: "sakura", name_zh: "樱花树", name_en: "Sakura", title_badge: "初露锋芒", status: "growing" as const, energy_current: 90, energy_required: 100, pomodoro_count: 8, planted_at: now - 259200, matured_at: null },
    history: [{ id: 1, species_id: "sakura", name_zh: "樱花树", name_en: "Sakura", title_badge: "初露锋芒", status: "mature" as const, energy_current: 100, energy_required: 100, pomodoro_count: 9, planted_at: now - 1209600, matured_at: now - 604800 }],
    active_session: null as ForestOverview["active_session"],
  },
  settings: {
    llm: { base_url: "https://api.openai.com/v1", model: "gpt-4o-mini", has_api_key: false, key_source: null },
    mcp: { transport: "both", host: "127.0.0.1", port: 39120, url: "http://127.0.0.1:39120/mcp", bearer_token: "preview".repeat(8).slice(0, 64), running: true, status_message: "浏览器预览数据 · 真实桌面应用由本机 Keychain 提供 Token" },
    pomodoro: { work_sec: 1500, short_break_sec: 300, reminder_interval_min: 10 },
  } as SettingsOverview,
};

const overview = (): DashboardOverview => ({ review: { due_count: state.cards.filter((card) => card.due_at <= now).length, total_cards: state.cards.length, reviewed_today: state.reviewedToday, mastered_cards: state.cards.filter((card) => card.repetitions >= 2).length, total_reviews: 14 + state.reviewedToday }, total_series: 1, total_lessons: 3, completed_lessons: 1, growing_tree: state.forest.growing, history_trees: state.forest.history.length, active_session: state.forest.active_session, continue_lesson: { lesson_id: 2, lesson_title: "Ep.02 Running Late", level_title: "Level 1 - Everyday Greetings", series_title: "Little Fox Daily US (Offline Sample)", is_completed: false } });

export async function mockCall<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  await new Promise((resolve) => window.setTimeout(resolve, 80));
  const input = (args?.input ?? {}) as Record<string, unknown>;
  switch (command) {
    case "cmd_dashboard_overview": return overview() as T;
    case "cmd_course_tree": return state.forest && mockSeries.map((item) => ({ ...item })) as T;
    case "cmd_get_lesson_detail": {
      const id = Number(input.id);
      const lessonInfo = mockSeries[0].levels.flatMap((level) => level.lessons.map((lesson) => ({ lesson, level }))).find((item) => item.lesson.id === id) ?? { lesson: mockSeries[0].levels[0].lessons[0], level: mockSeries[0].levels[0] };
      const assets = mockAssets.filter((asset) => asset.lesson_id === id);
      const detail: LessonDetailDto = { lesson: lessonInfo.lesson, level_id: lessonInfo.level.id, level_title: lessonInfo.level.title, series_id: 1, series_title: mockSeries[0].title, assets: assets.length ? assets : mockAssets.slice(0, 2), segments: [] };
      return detail as T;
    }
    case "cmd_search_text": {
      const query = String(input.query ?? "").toLowerCase();
      return mockAssets.filter((asset) => asset.extracted_text?.toLowerCase().includes(query)).map((asset) => { const lesson = mockSeries[0].levels.flatMap((level) => level.lessons).find((item) => item.id === asset.lesson_id)!; return { asset_id: asset.id, lesson_id: asset.lesson_id, lesson_title: lesson.title, level_title: "Level 2 - Coffee Shop & Work", series_title: mockSeries[0].title, asset_type: asset.asset_type, extracted_text: asset.extracted_text ?? "", snippet: asset.extracted_text ?? "" }; }) as T;
    }
    case "cmd_review_due": return state.cards.filter((card) => card.due_at <= now) as T;
    case "cmd_review_list": { const query = String(input.query ?? "").toLowerCase(); return state.cards.filter((card) => !query || card.term.includes(query) || JSON.stringify(card.payload).toLowerCase().includes(query)) as T; }
    case "cmd_review_stats": return overview().review as T;
    case "cmd_due_count": return overview().review.due_count as T;
    case "cmd_review_submit": {
      const id = Number(input.card_id); const quality = Number(input.quality);
      const card = state.cards.find((item) => item.id === id);
      if (card) { card.due_at = now + (quality >= 3 ? 86400 : 86400); card.last_reviewed_at = now; card.repetitions = quality >= 3 ? card.repetitions + 1 : 0; card.lapses += quality < 3 ? 1 : 0; card.interval_days = quality >= 3 ? Math.min(21, card.interval_days + 5) : 1; }
      state.reviewedToday += 1;
      return { card_id: id, quality, ease_factor: 2.65, interval_days: card?.interval_days ?? 1, repetitions: card?.repetitions ?? 1, lapses: card?.lapses ?? 0, due_at: card?.due_at ?? now + 86400 } as T;
    }
    case "cmd_forest_overview": return { ...state.forest } as T;
    case "cmd_focus_start": { const started = now; state.forest.active_session = { session_id: 100, tree_id: 2, lesson_id: null, duration_sec: Number(input.duration_sec), started_at: started }; return { session_id: 100, tree_id: 2, started_at: started } as T; }
    case "cmd_focus_complete": {
      const grew = state.forest.growing!; grew.energy_current += 10; grew.pomodoro_count += 1; const mature = grew.energy_current >= grew.energy_required; if (mature) { grew.status = "mature"; grew.matured_at = now; state.forest.history.unshift({ ...grew }); state.forest.growing = null; } state.forest.active_session = null;
      return { session_id: 100, tree_id: 2, species_id: "sakura", base_energy: 10, bonus_energy: 0, total_granted: 10, reviews_in_window: 0, ab_segments_in_window: 0, energy_current: grew.energy_current, energy_required: grew.energy_required, tree_status: grew.status, newly_matured: mature, overflow_energy: Math.max(0, grew.energy_current - grew.energy_required), title_badge: grew.title_badge } as T;
    }
    case "cmd_forest_plant_tree": { const species = state.forest.species.find((item) => item.id === input.species_id)!; state.forest.growing = { id: 3, species_id: species.id, name_zh: species.name_zh, name_en: species.name_en, title_badge: species.title_badge, status: "growing", energy_current: 0, energy_required: species.energy_required, pomodoro_count: 0, planted_at: now, matured_at: null }; return state.forest.growing as T; }
    case "cmd_settings_overview": return state.settings as T;
    case "cmd_settings_save_llm": state.settings.llm = { base_url: String(input.base_url), model: String(input.model), has_api_key: input.clear_api_key ? false : Boolean(input.api_key) || state.settings.llm.has_api_key, key_source: input.clear_api_key ? null : "keychain" }; return state.settings.llm as T;
    case "cmd_ai_expand_card": throw { code: "ERR_AI_AUTH", message: "浏览器预览未连接 AI 服务。请在真实桌面应用的设置中配置 API Key。" };
    case "cmd_ab_create": return { id: Date.now(), asset_id: Number(input.asset_id), label: String(input.label ?? "AB segment"), start_ms: Number(input.start_ms), end_ms: Number(input.end_ms), repeat_count: 0, created_at: now } as T;
    case "cmd_ab_increment": return 1 as T;
    case "cmd_ab_delete": return undefined as T;
    case "cmd_set_lesson_completed": { const info = mockSeries[0].levels.flatMap((level) => level.lessons).find((lesson) => lesson.id === input.lesson_id); if (info) info.is_completed = Boolean(input.completed); return info as T; }
    case "cmd_create_series": { const id = Date.now(); mockSeries.push({ id, title: String(input.title), source_type: "custom", description: (input.description as string | null) ?? null, cover_path: null, created_at: now, updated_at: now, levels: [], lesson_count: 0, completed_count: 0, sync_root: null, managed_root: "/home/builder/Library/courses/series-" + id, auto_sync_enabled: false, sync_interval_sec: 900, last_sync_at: null, last_sync_status: "idle", last_sync_message: "已创建应用受管目录", conflict_count: 0 }); return id as T; }
    case "cmd_update_series": { const item = mockSeries.find((s) => s.id === input.id); if (item) { item.title = String(input.title); item.description = (input.description as string | null) ?? null; } return undefined as T; }
    case "cmd_create_level": { const item = mockSeries.find((s) => s.id === input.series_id)!; const id = Date.now(); item.levels.push({ id, series_id: item.id, level_code: String(input.level_code), title: String(input.title), description: null, cover_path: null, sort_order: item.levels.length + 1, lessons: [], external_root: null, managed_root: null, auto_sync_enabled: false, sync_interval_sec: 900, last_sync_at: null, last_sync_status: null, last_sync_message: null, conflict_count: 0, folder_tree: null }); return id as T; }
    case "cmd_update_level_details": { const level = mockSeries.flatMap((s) => s.levels).find((l) => l.id === input.id); if (level) { level.title = String(input.title); level.description = (input.description as string | null) ?? null; } return undefined as T; }
    case "cmd_set_series_cover": case "cmd_set_level_cover": return null as T;
    case "cmd_link_course_folder": { const item = mockSeries.find((s) => s.id === input.series_id)!; item.sync_root = String(input.source_path); return { series_id: item.id, sync_root: item.sync_root, managed_root: item.managed_root, auto_sync_enabled: false, sync_interval_sec: 900, last_sync_at: null, last_sync_status: "idle", last_sync_message: "已绑定" } as T; }
    case "cmd_configure_auto_sync": { const item = mockSeries.find((s) => s.id === input.series_id)!; item.auto_sync_enabled = Boolean(input.auto_sync_enabled); item.sync_interval_sec = Number(input.sync_interval_sec); return { series_id: item.id, sync_root: item.sync_root, managed_root: item.managed_root, auto_sync_enabled: item.auto_sync_enabled, sync_interval_sec: item.sync_interval_sec, last_sync_at: item.last_sync_at, last_sync_status: item.last_sync_status, last_sync_message: item.last_sync_message } as T; }
    case "cmd_sync_course": { const item = mockSeries.find((s) => s.id === input.id)!; item.last_sync_at = now; item.last_sync_message = "同步完成：新增 0，更新 0，删除 0，重命名 0"; return { series_id: item.id, status: "success", added: 0, updated: 0, deleted: 0, renamed: 0, pushed: 0, pulled: 0, conflicts: [], synced_at: now, message: item.last_sync_message } as T; }
    case "cmd_sync_conflicts": return [] as T;
    case "cmd_resolve_sync_conflict": return [] as T;
    case "cmd_add_files_to_level": return { series_id: 1, lesson_ids: [], lessons_created: [], files_added: 0, sync_recommended: false } as T;
    case "cmd_rename_course_asset": { const out = { asset_id: Number(input.asset_id), series_id: 1, file_name: String(input.new_name), relative_path: String(input.new_name), written_to_source: false }; for (const s of mockSeries) for (const l of s.levels) for (const lesson of l.lessons) for (const f of lesson.files) if (f.id === out.asset_id) f.file_name = out.file_name; return out as T; }
    case "cmd_bind_level_folder": { const level = mockSeries.flatMap((s) => s.levels).find((l) => l.id === input.level_id)!; level.external_root = String(input.source_path); level.managed_root = "/home/builder/Library/levels/level-" + level.id; level.folder_tree = { name: "", relative_path: "", files: [], directories: [] }; return { level_id: level.id, series_id: level.series_id, external_root: level.external_root, managed_root: level.managed_root, auto_sync_enabled: false, sync_interval_sec: 900, last_sync_at: null, last_sync_status: "idle", last_sync_message: "已关联本地文件夹" } as T; }
    case "cmd_configure_level_auto_sync": { const level = mockSeries.flatMap((s) => s.levels).find((l) => l.id === input.level_id)!; level.auto_sync_enabled = Boolean(input.auto_sync_enabled); level.sync_interval_sec = Number(input.sync_interval_sec); return { level_id: level.id, series_id: level.series_id, external_root: level.external_root ?? "", managed_root: level.managed_root ?? "", auto_sync_enabled: level.auto_sync_enabled, sync_interval_sec: level.sync_interval_sec, last_sync_at: level.last_sync_at, last_sync_status: level.last_sync_status, last_sync_message: level.last_sync_message } as T; }
    case "cmd_sync_level_folder": { const level = mockSeries.flatMap((s) => s.levels).find((l) => l.id === input.level_id)!; const message = "分级同步完成：新增 0，更新 0，删除 0，推送 0，拉取 0"; level.last_sync_at = now; level.last_sync_message = message; return { level_id: level.id, status: "success", added: 0, updated: 0, deleted: 0, renamed: 0, pushed: 0, pulled: 0, conflicts: [], synced_at: now, message } as T; }
    case "cmd_level_sync_conflicts": return [] as T;
    case "cmd_resolve_level_sync_conflict": return [] as T;
    case "cmd_create_level_folder": return (String(input.parent_path || "") ? String(input.parent_path) + "/" : "") + String(input.name) as T;
    case "cmd_rename_level_folder": return (String(input.relative_path).includes("/") ? String(input.relative_path).split("/").slice(0, -1).join("/") + "/" : "") + String(input.new_name) as T;
    case "cmd_add_files_to_level_folder": return { level_id: Number(input.level_id), files_added: Array.isArray(input.file_paths) ? input.file_paths.length : 0, target_folder: String(input.target_folder ?? ""), sync_recommended: true } as T;
    default: throw { code: "ERR_INTERNAL", message: "该操作需要在 American Grove 桌面应用中使用。" };
  }
}

export type { ViewName };

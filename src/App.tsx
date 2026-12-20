import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Bell, Brain, Command, Leaf, Sparkles, X } from "lucide-react";
import { api, isTauri, toApiError } from "./lib/api";
import type { DashboardOverview, LevelSyncResult, SeriesDto, SyncResult, ViewName } from "./types";
import { BrandMark, Sidebar, Spinner, type ToastData } from "./components/Ui";
import { RightRail } from "./components/RightRail";
import { HomeView } from "./views/HomeView";
import { CoursesView } from "./views/CoursesView";
import { LessonView } from "./views/LessonView";
import { ReviewView } from "./views/ReviewView";
import { LibraryView } from "./views/LibraryView";
import { ForestView } from "./views/ForestView";
import { SettingsView } from "./views/SettingsView";

type Theme = "auto" | "light" | "dark";

function storedTheme(): Theme {
  const saved = window.localStorage.getItem("american-grove-theme");
  return saved === "light" || saved === "dark" ? saved : "auto";
}

export default function App() {
  const [view, setView] = useState<ViewName>("home");
  const [lessonId, setLessonId] = useState<number | null>(null);
  const [overview, setOverview] = useState<DashboardOverview | null>(null);
  const [series, setSeries] = useState<SeriesDto[]>([]);
  const [initialLoading, setInitialLoading] = useState(true);
  const [fatalError, setFatalError] = useState<string | null>(null);
  const [toast, setToast] = useState<ToastData | null>(null);
  const [theme, setTheme] = useState<Theme>(storedTheme);
  const toastTimer = useRef<number | null>(null);
  const mainRef = useRef<HTMLElement | null>(null);

  const notify = useCallback((message: string, tone: ToastData["tone"] = "info") => {
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    setToast({ id: Date.now(), message, tone });
    toastTimer.current = window.setTimeout(() => setToast(null), tone === "error" ? 5200 : 3300);
  }, []);

  const refreshOverview = useCallback(async () => { const next = await api.overview(); setOverview(next); }, []);
  const refreshCourses = useCallback(async () => { const next = await api.courses(); setSeries(next); }, []);
  const handleDataChanged = useCallback(async () => {
    try { const [nextOverview, nextSeries] = await Promise.all([api.overview(), api.courses()]); setOverview(nextOverview); setSeries(nextSeries); } catch (error) { notify(toApiError(error).message, "error"); }
  }, [notify]);

  useEffect(() => {
    void (async () => {
      try { const [nextOverview, nextSeries] = await Promise.all([api.overview(), api.courses()]); setOverview(nextOverview); setSeries(nextSeries); }
      catch (error) { setFatalError(toApiError(error).message); }
      finally { setInitialLoading(false); }
    })();
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    window.localStorage.setItem("american-grove-theme", theme);
  }, [theme]);

  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let cleanup: (() => void)[] = [];
    void Promise.all([
      listen<number>("due-count", (event) => { setOverview((previous) => previous ? { ...previous, review: { ...previous.review, due_count: event.payload } } : previous); }),
      listen<string>("navigate", (event) => { if (event.payload === "review") navigateTo("review", false); }),
      listen<number>("due-reminder", (event) => { notify("有 " + event.payload + " 张词卡到期了。点击通知或这里开始复习。", "info"); }),
      listen<SyncResult>("course-sync-updated", (event) => {
        void refreshCourses();
        if (event.payload.conflicts.length > 0) notify(event.payload.message, "info");
        else if (event.payload.added + event.payload.updated + event.payload.deleted + event.payload.renamed > 0) notify("自动同步：" + event.payload.message, "success");
      }),
      listen<LevelSyncResult>("level-sync-updated", (event) => {
        void refreshCourses();
        if (event.payload.conflicts.length > 0) notify(event.payload.message, "info");
        else if (event.payload.added + event.payload.updated + event.payload.deleted + event.payload.pushed + event.payload.pulled > 0) notify("分级自动同步：" + event.payload.message, "success");
      }),
    ]).then((unlisteners) => { if (disposed) unlisteners.forEach((fn) => fn()); else cleanup = unlisteners; });
    return () => { disposed = true; cleanup.forEach((fn) => fn()); };
  }, [notify, refreshCourses]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => () => { if (toastTimer.current) window.clearTimeout(toastTimer.current); }, []);
  useEffect(() => { if (mainRef.current) mainRef.current.scrollTop = 0; }, [view, lessonId]);

  function navigateTo(next: ViewName, resetLesson = true) {
    if (resetLesson) setLessonId(null);
    setView(next);
  }

  function openLesson(id: number) {
    setLessonId(id);
    setView("lesson");
  }

  if (initialLoading) return (
    <div className="grid h-full place-items-center bg-[#173d2a] text-[#f4f0e4]">
      <div className="text-center"><div className="mx-auto animate-float"><BrandMark size={58} /></div><div className="display mt-4 text-2xl font-semibold tracking-tight">American Grove</div><div className="mt-2 flex items-center justify-center gap-2 text-[10px] font-semibold uppercase tracking-[.2em] text-[#a9c2b2]"><Spinner size={12} /> Growing your private grove</div></div>
    </div>
  );
  if (fatalError) return (
    <div className="grid h-full place-items-center bg-[#173d2a] p-8 text-[#f4f0e4]">
      <div className="max-w-md text-center"><BrandMark size={52} /><h1 className="display mt-5 text-2xl font-semibold">林间暂时没有打开</h1><p className="mt-3 text-sm leading-relaxed text-[#b7cbbd]">{fatalError}</p><p className="mt-4 text-xs text-[#8da99a]">请确认应用具有访问登录钥匙串的权限，然后重新打开 American Grove。</p></div>
    </div>
  );

  return (
    <div className="flex h-full w-full overflow-hidden bg-canvas text-ink">
      <Sidebar view={view} onNavigate={(next) => navigateTo(next)} dueCount={overview?.review.due_count ?? 0} />
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="drag-region glass relative z-20 flex h-[58px] shrink-0 items-center justify-between border-b border-line px-7">
          <div className="flex items-center gap-2 text-[11px] text-muted"><span className="font-semibold text-ink">{view === "lesson" ? "课程播放器" : view === "home" ? "今日林间" : view === "courses" ? "分级课程" : view === "review" ? "记忆复习" : view === "library" ? "我的词库" : view === "forest" ? "专注森林" : "设置"}</span><span className="text-muted/40">/</span><span>{view === "lesson" ? "Listening & shadowing" : view === "forest" ? "Focus session" : "American Grove"}</span></div>
          <div className="no-drag flex items-center gap-2">
            <button onClick={() => navigateTo("review")} className="group flex items-center gap-2 rounded-full border border-line bg-panel/80 px-3 py-1.5 text-[10px] font-semibold text-muted transition hover:border-forest/30 hover:text-forest"><span className="relative"><Bell size={13} />{(overview?.review.due_count ?? 0) > 0 && <span className="absolute -right-1 -top-1 h-1.5 w-1.5 rounded-full bg-coral ring-2 ring-panel" />}</span>{overview?.review.due_count ? overview.review.due_count + " 张待复习" : "记忆已安稳"}</button>
            <button onClick={() => navigateTo("settings")} className="flex h-8 w-8 items-center justify-center rounded-full bg-forest text-[10px] font-bold text-white shadow-sm">AG</button>
          </div>
        </header>
        <div className="flex min-h-0 flex-1">
          <main ref={mainRef} className="min-w-0 flex-1 overflow-y-auto px-7 pb-10 pt-5">
            {view === "home" && overview && <HomeView overview={overview} onNavigate={(next) => navigateTo(next)} onOpenLesson={openLesson} />}
            {view === "courses" && <CoursesView series={series} onOpenLesson={openLesson} onRefresh={async () => { await refreshCourses(); await refreshOverview(); }} notify={notify} />}
            {view === "lesson" && lessonId !== null && <LessonView key={lessonId} lessonId={lessonId} onBack={() => { setView("courses"); setLessonId(null); void refreshCourses(); }} notify={notify} onDataChanged={handleDataChanged} onOpenSettings={() => navigateTo("settings")} />}
            {view === "review" && <ReviewView notify={notify} onDataChanged={refreshOverview} onNavigate={(next) => navigateTo(next)} />}
            {view === "library" && <LibraryView notify={notify} />}
            {view === "forest" && <ForestView notify={notify} onDataChanged={handleDataChanged} />}
            {view === "settings" && <SettingsView notify={notify} onDataChanged={handleDataChanged} theme={theme} onThemeChange={setTheme} />}
          </main>
          <RightRail view={view} overview={overview} onNavigate={(next) => navigateTo(next)} />
        </div>
      </div>
      {toast && (
        <div className={"pointer-events-none fixed bottom-6 right-6 z-50 flex max-w-[430px] animate-fade-up items-start gap-3 rounded-[18px] border px-4 py-3 text-xs shadow-2xl backdrop-blur-xl " + (toast.tone === "error" ? "border-coral/35 bg-[#3a2420]/95 text-[#ffe9e3]" : toast.tone === "success" ? "border-forest/30 bg-[#173d2a]/95 text-[#f5f1e5]" : "border-line bg-panel/95 text-ink")}>
          <span className={"mt-0.5 grid h-6 w-6 shrink-0 place-items-center rounded-lg " + (toast.tone === "error" ? "bg-coral/20 text-[#ff9c86]" : "bg-white/10 text-[#f2a28e]")}>{toast.tone === "error" ? <X size={13} /> : <Sparkles size={13} />}</span>
          <span className="leading-relaxed">{toast.message}</span>
        </div>
      )}
    </div>
  );
}

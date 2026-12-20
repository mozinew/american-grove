import { useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { BookOpen, Check, ChevronDown, ChevronRight, FileArchive, FileText, FolderOpen, Headphones, Layers3, PlayCircle, Search, Trash2, Upload, X } from "lucide-react";
import { api, assetTypeLabel, toApiError } from "../lib/api";
import type { SearchHitDto, SeriesDto } from "../types";
import { EmptyState, PageHeader, ProgressBar, Spinner, type ToastData } from "../components/Ui";

interface Props { series: SeriesDto[]; onOpenLesson: (id: number) => void; onRefresh: () => Promise<void>; notify: (message: string, tone?: ToastData["tone"]) => void }

export function CoursesView({ series, onOpenLesson, onRefresh, notify }: Props) {
  const [expanded, setExpanded] = useState<Record<number, boolean>>(() => Object.fromEntries(series.map((item) => [item.id, true])));
  const [importing, setImporting] = useState<"folder" | "zip" | null>(null);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHitDto[] | null>(null);
  const [searching, setSearching] = useState(false);
  const totals = useMemo(() => series.reduce((acc, item) => ({ lessons: acc.lessons + item.lesson_count, completed: acc.completed + item.completed_count }), { lessons: 0, completed: 0 }), [series]);

  async function importCourse(kind: "folder" | "zip") {
    try {
      const selected = await open(kind === "folder" ? { directory: true, multiple: false, title: "选择课程文件夹（Series → Level → Lesson）" } : { directory: false, multiple: false, title: "选择课程 ZIP 压缩包", filters: [{ name: "ZIP 课程包", extensions: ["zip"] }] });
      if (!selected || Array.isArray(selected)) return;
      setImporting(kind);
      const result = await api.importPath(selected);
      await onRefresh();
      notify(`已导入 ${result.series.length} 门课程，共 ${result.total_lessons} 节课、${result.total_assets} 个素材。`, "success");
    } catch (error) {
      notify(toApiError(error).message, "error");
    } finally { setImporting(null); }
  }

  async function runSearch() {
    if (!query.trim()) { setHits(null); return; }
    setSearching(true);
    try { setHits(await api.search(query.trim(), 30)); } catch (error) { notify(toApiError(error).message, "error"); } finally { setSearching(false); }
  }

  async function removeSeries(id: number, title: string) {
    try { await api.deleteSeries(id); await onRefresh(); notify(`已删除课程「${title}」`, "info"); } catch (error) { notify(toApiError(error).message, "error"); }
  }

  return (
    <div className="page-enter">
      <PageHeader eyebrow="Graded listening library" title="分级课程" description="把 Little Fox 风格的 Series → Level → Lesson 素材放进同一座私人图书馆。支持文件夹和 ZIP 导入，自动读取视频、音频、字幕、PDF、Word 与文本。" action={<div className="flex gap-2"><button className="btn-secondary" disabled={!!importing} onClick={() => importCourse("folder")}>{importing === "folder" ? <Spinner size={15} /> : <FolderOpen size={15} />} 导入文件夹</button><button className="btn-primary" disabled={!!importing} onClick={() => importCourse("zip")}>{importing === "zip" ? <Spinner size={15} /> : <FileArchive size={15} />} 导入 ZIP</button></div>} />

      <div className="card-flat mb-5 flex items-center gap-3 p-2 pl-4">
        <Search size={17} className="shrink-0 text-muted" />
        <input value={query} onChange={(event) => { setQuery(event.target.value); if (!event.target.value) setHits(null); }} onKeyDown={(event) => { if (event.key === "Enter") void runSearch(); }} className="min-w-0 flex-1 bg-transparent py-2 text-sm outline-none placeholder:text-muted/60" placeholder="全文检索课程标题、字幕与 PDF / Word 正文…" />
        {hits !== null && <button className="icon-btn !h-8 !w-8" onClick={() => { setHits(null); setQuery(""); }}><X size={15} /></button>}
        <button className="btn-primary !px-4 !py-2" onClick={() => void runSearch()} disabled={searching}>{searching ? <Spinner size={14} /> : <Search size={14} />} 检索</button>
      </div>

      {hits !== null ? (
        <section className="mb-5 space-y-2 animate-fade-up">
          <div className="flex items-center justify-between px-1"><span className="eyebrow">Search results</span><span className="text-xs text-muted">找到 {hits.length} 条正文片段</span></div>
          {hits.length === 0 ? <EmptyState icon={<Search size={25} />} title="没有找到对应文本" description="试试更短的关键词。已经导入的 SRT、PDF 与 DOCX 会在导入时自动提取正文并建立 FTS5 索引。" /> : hits.map((hit) => (
            <button key={`${hit.asset_id}-${hit.lesson_id}`} onClick={() => onOpenLesson(hit.lesson_id)} className="card-flat block w-full p-4 text-left transition hover:border-forest/40 hover:bg-forest-soft/30">
              <div className="flex items-center gap-2"><span className="chip-green">{assetTypeLabel[hit.asset_type] ?? hit.asset_type}</span><span className="text-xs font-semibold">{hit.lesson_title}</span><span className="ml-auto text-[10px] text-muted">{hit.series_title} · {hit.level_title}</span></div>
              <p className="mt-2.5 text-[13px] leading-relaxed text-ink/85">{hit.snippet}</p>
            </button>
          ))}
        </section>
      ) : null}

      {series.length === 0 ? (
        <EmptyState icon={<BookOpen size={26} />} title="课程书架还没有内容" description="选择一个课程文件夹或 ZIP 包开始导入。应用会复制素材到自己的资料库，并按文件夹中的 Level 与 Lesson 自动编排课程。" action={<button className="btn-primary" onClick={() => importCourse("folder")}><Upload size={15} /> 导入第一门课程</button>} />
      ) : (
        <>
          <div className="mb-4 flex items-center gap-3"><span className="chip-green"><Layers3 size={13} /> {series.length} 门课程</span><span className="chip">{totals.completed}/{totals.lessons} 节完成</span><div className="ml-auto w-36"><ProgressBar value={totals.lessons ? totals.completed / totals.lessons * 100 : 0} /></div></div>
          <div className="space-y-4">
            {series.map((item) => {
              const isOpen = expanded[item.id] ?? true;
              return (
                <article key={item.id} className="card overflow-hidden">
                  <div className="flex items-center gap-4 p-5">
                    <button onClick={() => setExpanded((prev) => ({ ...prev, [item.id]: !isOpen }))} className="icon-btn -ml-2">{isOpen ? <ChevronDown size={18} /> : <ChevronRight size={18} />}</button>
                    <div className="relative grid h-14 w-14 shrink-0 place-items-center overflow-hidden rounded-[18px] bg-[#173d2a] text-[#f4ecd8]"><div className="absolute inset-0 opacity-25 paper-grain" /><BookOpen size={24} className="relative" /><span className="absolute right-1.5 top-1.5 h-2 w-2 rounded-full bg-coral" /></div>
                    <div className="min-w-0 flex-1"><div className="flex flex-wrap items-center gap-2"><h2 className="display truncate text-[20px] font-semibold">{item.title}</h2><span className={item.source_type === "little_fox" ? "chip-coral" : "chip"}>{item.source_type === "little_fox" ? "Little Fox" : "自定义"}</span></div><p className="mt-1 text-xs text-muted">{item.levels.length} 个级别 · {item.lesson_count} 节课 · {item.description ?? "本地分级课程"}</p></div>
                    <div className="w-28 text-right"><div className="text-xs font-semibold text-forest">{item.completed_count} / {item.lesson_count}</div><ProgressBar className="mt-2" value={item.lesson_count ? item.completed_count / item.lesson_count * 100 : 0} /></div>
                    <button className="icon-btn text-muted hover:!bg-coral-soft hover:!text-coral" title="删除课程" onClick={() => removeSeries(item.id, item.title)}><Trash2 size={15} /></button>
                  </div>
                  {isOpen && <div className="border-t border-line bg-bg/45 px-5 pb-5 pt-3">{item.levels.map((level) => (
                    <div key={level.id} className="mt-3 first:mt-0">
                      <div className="mb-2 flex items-center gap-2 px-2"><span className="grid h-6 min-w-10 place-items-center rounded-lg bg-forest px-2 font-mono text-[9px] font-bold uppercase tracking-wider text-white">{level.level_code}</span><span className="text-xs font-bold text-ink">{level.title}</span><span className="text-[10px] text-muted">{level.lessons.length} lessons</span></div>
                      <div className="grid grid-cols-2 gap-2 2xl:grid-cols-3">
                        {level.lessons.map((lesson) => (
                          <button key={lesson.id} onClick={() => onOpenLesson(lesson.id)} className="group flex items-center gap-3 rounded-[16px] border border-transparent bg-panel p-3 text-left transition hover:border-line hover:shadow-card">
                            <span className={`grid h-9 w-9 shrink-0 place-items-center rounded-xl ${lesson.is_completed ? "bg-forest text-white" : "bg-forest-soft text-forest"}`}>{lesson.is_completed ? <Check size={16} strokeWidth={2.5} /> : <Headphones size={15} />}</span>
                            <span className="min-w-0 flex-1"><span className="block truncate text-xs font-semibold">{lesson.title}</span><span className="mt-0.5 block text-[10px] text-muted">{lesson.asset_count} 个素材{lesson.duration_ms > 0 ? ` · ${Math.round(lesson.duration_ms / 1000)} 秒` : ""}</span></span>
                            <PlayCircle size={17} className="shrink-0 text-muted/50 transition group-hover:text-forest" />
                          </button>
                        ))}
                        {level.lessons.length === 0 && <div className="col-span-full rounded-xl border border-dashed border-line p-4 text-center text-xs text-muted"><FileText size={15} className="mx-auto mb-1" />这个级别还没有课时</div>}
                      </div>
                    </div>
                  ))}</div>}
                </article>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}

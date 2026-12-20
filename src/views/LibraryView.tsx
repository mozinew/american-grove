import { useCallback, useEffect, useMemo, useState } from "react";
import { BookMarked, CheckCircle2, ChevronRight, Clock3, Filter, Library, Search, Sparkles, Volume2 } from "lucide-react";
import { api, relativeDue, toApiError } from "../lib/api";
import type { FlashcardDto, EntryType } from "../types";
import { EmptyState, PageHeader, ProgressBar, Spinner, type ToastData } from "../components/Ui";

export function LibraryView({ notify }: { notify: (message: string, tone?: ToastData["tone"]) => void }) {
  const [cards, setCards] = useState<FlashcardDto[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [filter, setFilter] = useState<"all" | EntryType>("all");
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const load = useCallback(async (search?: string) => {
    setLoading(true);
    try { const result = await api.cards(search); setCards(result); setSelectedId((previous) => previous && result.some((card) => card.id === previous) ? previous : result[0]?.id ?? null); } catch (error) { notify(toApiError(error).message, "error"); } finally { setLoading(false); }
  }, [notify]);
  useEffect(() => { void load(); }, [load]);
  const filtered = useMemo(() => cards.filter((card) => filter === "all" || card.entry_type === filter), [cards, filter]);
  const selected = filtered.find((card) => card.id === selectedId) ?? cards.find((card) => card.id === selectedId) ?? null;
  const now = Math.floor(Date.now() / 1000);
  const counts = useMemo(() => ({ word: cards.filter((card) => card.entry_type === "word").length, phrase: cards.filter((card) => card.entry_type === "phrase").length, slang: cards.filter((card) => card.entry_type === "slang").length }), [cards]);

  return (
    <div className="page-enter">
      <PageHeader eyebrow="Personal lexicon" title="我的词库" description="从课程、字幕和划词中收集的美语表达，都安静地保存在这里。留意每张卡片的记忆状态，复习进度由 SM-2 自动安排。" action={<div className="chip"><BookMarked size={13} /> {cards.length} 张卡片</div>} />
      <div className="mb-4 flex flex-wrap items-center gap-2"><div className="card-flat flex min-w-[260px] flex-1 items-center gap-2 px-4 py-1"><Search size={15} className="text-muted" /><input className="min-w-0 flex-1 bg-transparent py-2 text-sm outline-none" value={query} onChange={(event) => setQuery(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter") void load(query); }} placeholder="搜索词条或释义…" /><button className="text-[11px] font-bold text-forest" onClick={() => void load(query)}>搜索</button></div>{([["all", `全部 ${cards.length}`], ["word", `单词 ${counts.word}`], ["phrase", `短语 ${counts.phrase}`], ["slang", `俚语 ${counts.slang}`]] as ["all" | EntryType, string][]).map(([value, label]) => <button key={value} onClick={() => setFilter(value)} className={`rounded-full px-3.5 py-2 text-[11px] font-semibold transition ${filter === value ? "bg-forest text-white" : "border border-line bg-panel text-muted hover:text-ink"}`}>{label}</button>)}</div>
      {loading ? <div className="grid h-[50vh] place-items-center text-muted"><Spinner size={24} /></div> : filtered.length === 0 ? <EmptyState icon={<Library size={26} />} title="词库还是空的" description="完成一次划词，或输入想学的美语表达。生成的词卡会立即出现在这里，并在今天的复习队列中等你。" /> : (
        <div className="grid grid-cols-[.92fr_1.08fr] gap-4">
          <div className="card-flat max-h-[598px] divide-y divide-line overflow-y-auto p-1.5">
            {filtered.map((card) => { const due = card.due_at <= now; return <button key={card.id} onClick={() => setSelectedId(card.id)} className={`flex w-full items-center gap-3 rounded-[16px] px-3 py-3 text-left transition ${selected?.id === card.id ? "bg-forest-soft/80" : "hover:bg-panel-2/70"}`}><span className={`grid h-9 w-9 shrink-0 place-items-center rounded-xl font-display text-[16px] font-semibold ${selected?.id === card.id ? "bg-forest text-white" : "bg-panel-2 text-forest"}`}>{card.term.charAt(0).toUpperCase()}</span><span className="min-w-0 flex-1"><span className="block truncate text-[13px] font-semibold">{card.term}</span><span className="mt-0.5 block truncate text-[10px] text-muted">{card.phonetic_us ?? card.payload.phonetic_us ?? "—"} · {card.payload.meanings_zh?.[0] ?? "暂无释义"}</span></span><span className="flex shrink-0 flex-col items-end gap-1"><span className="chip !px-2 !py-0.5 !text-[9px]">{card.entry_type}</span><span className={`text-[9px] ${due ? "font-semibold text-coral" : "text-muted"}`}>{relativeDue(card.due_at)}</span></span><ChevronRight size={14} className="shrink-0 text-muted/40" /></button>; })}
          </div>
          {selected ? (
            <article className="card max-h-[598px] overflow-y-auto">
              <div className="relative overflow-hidden bg-[#173d2a] px-6 py-6 text-[#f7f3e7]"><div className="absolute inset-0 opacity-20 paper-grain" /><div className="pointer-events-none absolute -right-10 -top-24 h-52 w-52 rounded-full border border-white/10" /><div className="relative"><div className="flex items-center gap-2"><span className="rounded-full border border-white/15 bg-white/10 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-[#c5d8ca]">{selected.entry_type}</span><span className="rounded-full border border-white/15 bg-white/10 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-[#c5d8ca]">{selected.payload.register ?? "neutral"}</span><button onClick={() => setSelectedId(null)} className="ml-auto text-[10px] text-white/50 hover:text-white">关闭</button></div><h2 className="display mt-5 text-[36px] font-semibold leading-none tracking-[-.03em]">{selected.term}</h2><div className="mt-3 flex items-center gap-2 font-mono text-[13px] text-[#f3a08c]"><Volume2 size={14} />{selected.phonetic_us ?? selected.payload.phonetic_us ?? "—"}<span className="ml-2 font-sans text-[11px] text-white/55">{selected.pos_summary ?? selected.payload.parts_of_speech?.join(" / ")}</span></div></div></div>
              <div className="space-y-5 p-5">
                <div><div className="eyebrow mb-1.5">Memory schedule</div><div className="grid grid-cols-4 gap-2">{[["状态", selected.due_at <= now ? "待复习" : "已排期"], ["下次复习", relativeDue(selected.due_at)], ["记忆间隔", `${selected.interval_days} 天`], ["难度系数", selected.ease_factor.toFixed(2)]].map(([label, value]) => <div key={label} className="rounded-xl bg-panel-2 p-2.5"><div className="text-[9px] text-muted">{label}</div><div className="mt-1 text-[11px] font-semibold">{value}</div></div>)}</div><ProgressBar className="mt-3" value={Math.min(100, selected.repetitions * 22)} /></div>
                <div><div className="eyebrow mb-2">释义</div><div className="space-y-1.5">{selected.payload.meanings_zh?.map((item, index) => <div key={index} className="text-[13px] font-medium leading-relaxed"><span className="mr-2 font-mono text-[10px] text-coral">0{index + 1}</span>{item}</div>)}</div>{selected.payload.meanings_en?.length ? <p className="mt-2 text-[11px] leading-relaxed text-muted">{selected.payload.meanings_en.join(" · ")}</p> : null}</div>
                {selected.payload.idiom_note && <div className="rounded-2xl border border-line bg-bg/60 p-4"><div className="eyebrow mb-1.5"><Sparkles size={11} className="mr-1 inline" />习语 / 搭配说明</div><p className="text-xs leading-relaxed text-ink/80">{selected.payload.idiom_note}</p></div>}
                {selected.payload.examples?.map((example, index) => <div key={index}><div className="mb-1.5 flex items-center gap-2"><span className="eyebrow">Example {String(index + 1).padStart(2, "0")}</span>{example.scene && <span className="chip !py-0.5 !text-[9px]">{example.scene}</span>}</div><div className="rounded-2xl border border-line p-4"><p className="text-[13px] font-medium leading-relaxed">{example.en}</p><p className="mt-1.5 text-xs leading-relaxed text-muted">{example.zh}</p>{example.pronunciation_tip && <p className="mt-2 text-[10px] text-forest"><Volume2 size={11} className="mr-1 inline" />{example.pronunciation_tip}</p>}</div></div>)}
                <div className="grid grid-cols-2 gap-3">
                  {selected.payload.collocations?.length ? <div className="rounded-2xl bg-panel-2 p-3.5"><div className="eyebrow mb-2">Collocations</div>{selected.payload.collocations.slice(0, 5).map((item, index) => <div key={index} className="mb-1.5 text-[11px]"><b>{item.phrase}</b><span className="text-muted"> · {item.zh}</span></div>)}</div> : null}
                  {selected.payload.related_terms?.length ? <div className="rounded-2xl bg-panel-2 p-3.5"><div className="eyebrow mb-2">Related</div>{selected.payload.related_terms.slice(0, 5).map((item, index) => <div key={index} className="mb-1.5 text-[11px]"><b>{item.term}</b><span className="text-muted"> · {item.zh}</span></div>)}</div> : null}
                  {selected.payload.roots_affixes?.length ? <div className="rounded-2xl bg-panel-2 p-3.5"><div className="eyebrow mb-2">Roots & affixes</div>{selected.payload.roots_affixes.slice(0, 5).map((item, index) => <div key={index} className="mb-1.5 text-[11px]"><b className="text-forest">{item.morpheme}</b><span className="text-muted"> · {item.role} · {item.meaning}</span></div>)}</div> : null}
                  {selected.payload.media_hints?.image_search_query && <div className="rounded-2xl bg-panel-2 p-3.5"><div className="eyebrow mb-2">Media study hint</div><p className="text-[11px] leading-relaxed text-muted">意象检索：{selected.payload.media_hints.image_search_query}</p>{selected.payload.media_hints.video_study_prompt && <p className="mt-1.5 text-[11px] leading-relaxed text-muted">{selected.payload.media_hints.video_study_prompt}</p>}</div>}
                </div>
                {selected.source_context && <div className="rounded-2xl border border-line bg-bg/50 p-4"><div className="eyebrow mb-2"><Clock3 size={11} className="mr-1 inline" />来源语境</div>{selected.source_context.split(" || ").map((item, index) => <p key={index} className="mb-1 text-[11px] leading-relaxed text-muted">“{item}”</p>)}</div>}
              </div>
            </article>
          ) : null}
        </div>
      )}
    </div>
  );
}

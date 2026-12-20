import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowRight, BookOpen, Brain, CheckCircle2, ChevronRight, Eye, Leaf, Lightbulb, RotateCcw, Sparkles, Volume2 } from "lucide-react";
import { api, relativeDue, toApiError } from "../lib/api";
import type { FlashcardDto, ReviewStats, SubmitReviewOutput, ViewName } from "../types";
import { EmptyState, Kbd, PageHeader, ProgressBar, Spinner, type ToastData } from "../components/Ui";

interface Props { notify: (message: string, tone?: ToastData["tone"]) => void; onDataChanged: () => Promise<void>; onNavigate: (view: ViewName) => void }
const ratings = [
  { q: 0, label: "完全忘记", hint: "Again", color: "#c65545" },
  { q: 1, label: "只剩印象", hint: "Hard", color: "#d46b4f" },
  { q: 2, label: "很模糊", hint: "Tough", color: "#da8a50" },
  { q: 3, label: "勉强想起", hint: "Okay", color: "#b69a43" },
  { q: 4, label: "顺利想起", hint: "Good", color: "#5a9666" },
  { q: 5, label: "脱口而出", hint: "Easy", color: "#2e6f40" },
];

export function ReviewView({ notify, onDataChanged, onNavigate }: Props) {
  const [cards, setCards] = useState<FlashcardDto[]>([]);
  const [stats, setStats] = useState<ReviewStats | null>(null);
  const [loading, setLoading] = useState(true);
  const [flipped, setFlipped] = useState(false);
  const [submitting, setSubmitting] = useState<number | null>(null);
  const [lastResult, setLastResult] = useState<SubmitReviewOutput | null>(null);
  const [initialTotal, setInitialTotal] = useState(0);
  const shownAt = useRef(Date.now());
  const card = cards[0] ?? null;

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [due, nextStats] = await Promise.all([api.due(100), api.stats()]);
      setCards(due); setStats(nextStats); setInitialTotal(due.length); setFlipped(false); setLastResult(null); shownAt.current = Date.now();
    } catch (error) { notify(toApiError(error).message, "error"); } finally { setLoading(false); }
  }, [notify]);
  useEffect(() => { void load(); }, [load]);

  const submit = useCallback(async (quality: number) => {
    if (!card || submitting !== null) return;
    setSubmitting(quality);
    try {
      const output = await api.submitReview(card.id, quality, Date.now() - shownAt.current);
      setLastResult(output); setCards((previous) => previous.slice(1)); setFlipped(false); shownAt.current = Date.now();
      const nextStats = await api.stats(); setStats(nextStats);
      await onDataChanged();
      notify(quality >= 3 ? `记住了。下次将在 ${relativeDue(output.due_at)} 再见。` : "没关系，1 天后会再遇见它。", quality >= 3 ? "success" : "info");
    } catch (error) { notify(toApiError(error).message, "error"); } finally { setSubmitting(null); }
  }, [card, notify, onDataChanged, submitting]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && (["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName) || target.isContentEditable)) return;
      if ((event.code === "Space" || event.key === "Enter") && card) { event.preventDefault(); setFlipped((value) => !value); }
      if (flipped && /^[0-5]$/.test(event.key) && submitting === null) { event.preventDefault(); void submit(Number(event.key)); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [card, flipped, submit, submitting]);

  if (loading) return <div className="grid h-[70vh] place-items-center text-muted"><div className="text-center"><Spinner size={26} /><div className="mt-3 text-xs">正在翻找到期的记忆…</div></div></div>;
  const completed = initialTotal - cards.length;
  const progress = initialTotal > 0 ? completed / initialTotal * 100 : 100;

  return (
    <div className="page-enter">
      <PageHeader eyebrow="Spaced repetition · SM-2" title="记忆复习" description="先凭直觉回想，再翻开答案。0–2 会被温柔地放回明天，3–5 会让下一次相遇来得更晚一些。" action={<div className="flex items-center gap-2"><span className="chip"><Brain size={13} /> {stats?.total_cards ?? 0} 张词卡</span><button className="btn-secondary !px-3.5" onClick={() => void load()}><RotateCcw size={14} /> 刷新队列</button></div>} />

      {!card ? (
        <div className="space-y-5">
          <EmptyState icon={<CheckCircle2 size={27} />} title={completed > 0 ? `这一轮完成了 ${completed} 张词卡` : "此刻没有到期词卡"} description={completed > 0 ? "每一次主动回想都在加深记忆痕迹。新到期的卡片会按 SM-2 计划自动出现。" : "可以去听一节课、把新表达做成词卡，或者开始一段专注。记忆会在合适的时间回来找你。"} action={<div className="flex gap-2"><button className="btn-primary" onClick={() => onNavigate("courses")}><BookOpen size={15} /> 去听一节课</button><button className="btn-secondary" onClick={() => onNavigate("library")}>打开词库 <ArrowRight size={14} /></button></div>} />
          <div className="grid grid-cols-3 gap-3">{[["今日复习", stats?.reviewed_today ?? 0], ["已经掌握", stats?.mastered_cards ?? 0], ["累计回忆", stats?.total_reviews ?? 0]].map(([label, value]) => <div key={label} className="card-flat p-4 text-center"><div className="display text-2xl font-semibold">{value}</div><div className="mt-1 text-[11px] text-muted">{label}</div></div>)}</div>
        </div>
      ) : (
        <div>
          <div className="mb-4 flex items-center gap-3"><span className="text-xs font-semibold text-forest">{completed + 1} <span className="font-normal text-muted">/ {initialTotal}</span></span><div className="flex-1"><ProgressBar value={progress} /></div><span className="text-[11px] text-muted">还剩 {cards.length} 张</span></div>
          <div className="flip-card mx-auto h-[500px] w-full max-w-[760px]">
            <div className={`flip-inner ${flipped ? "flipped" : ""}`}>
              <div className="flip-face card flex flex-col overflow-hidden">
                <div className="relative flex flex-1 flex-col items-center justify-center overflow-hidden px-9 py-8 text-center">
                  <div className="pointer-events-none absolute -left-24 -top-24 h-72 w-72 rounded-full border border-forest/10" /><div className="pointer-events-none absolute -right-20 -bottom-28 h-80 w-80 rounded-full bg-forest-soft/60" />
                  <div className="relative flex items-center gap-2"><span className="chip-green">{card.entry_type}</span>{typeof card.payload.register === "string" && <span className="chip">{card.payload.register}</span>}<span className="chip">{card.interval_days === 0 ? "新词卡" : `间隔 ${card.interval_days} 天`}</span></div>
                  <div className="display relative mt-9 text-[54px] font-semibold leading-[1.05] tracking-[-.035em] text-ink">{card.term}</div>
                  {card.phonetic_us && <div className="relative mt-4 flex items-center gap-2 font-mono text-[15px] text-forest"><Volume2 size={16} /> {card.phonetic_us}</div>}
                  {card.pos_summary && <div className="relative mt-2 text-xs italic text-muted">{card.pos_summary}</div>}
                  {card.source_context && <div className="relative mt-8 max-w-lg rounded-2xl border border-line bg-bg/65 px-5 py-3 text-left"><div className="eyebrow mb-1">From your lessons</div><p className="line-clamp-2 text-xs leading-relaxed text-muted">{card.source_context.split(" || ")[0]}</p></div>}
                  <div className="relative mt-8 text-[11px] text-muted">先在心里说出它的意思、语气和一个例句</div>
                </div>
                <div className="border-t border-line bg-bg/45 px-6 py-4"><button onClick={() => setFlipped(true)} className="btn-primary mx-auto !px-7"><Eye size={16} /> 翻看答案 <span className="ml-2 flex items-center gap-1 opacity-75"><Kbd>Space</Kbd></span></button></div>
              </div>

              <div className="flip-face flip-back card flex flex-col overflow-hidden">
                <div className="flex items-center justify-between border-b border-line px-6 py-4"><div><div className="display text-[24px] font-semibold leading-none">{card.term}</div><div className="mt-1.5 font-mono text-[11px] text-forest">{card.phonetic_us ?? ""} <span className="font-sans text-muted">· {card.pos_summary ?? ""}</span></div></div><div className="flex gap-2"><button className="btn-ghost !px-3" onClick={() => setFlipped(false)}><RotateCcw size={13} /> 返回问题</button></div></div>
                <div className="flex-1 space-y-4 overflow-y-auto px-6 py-5">
                  <div><div className="eyebrow mb-2">Meaning · 释义</div><div className="space-y-2">{card.payload.meanings_zh?.slice(0, 4).map((meaning, index) => <div key={index} className="flex items-start gap-2.5 text-[15px] font-medium leading-relaxed text-ink"><span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-coral" />{meaning}</div>)}{!card.payload.meanings_zh?.length && <p className="text-sm text-muted">这张词卡来自早期数据，尚未包含中文释义。</p>}</div>{card.payload.meanings_en?.length ? <p className="mt-2 pl-4 text-xs leading-relaxed text-muted">{card.payload.meanings_en.slice(0, 2).join(" · ")}</p> : null}</div>
                  {card.payload.examples?.slice(0, 2).map((example, index) => <div key={index} className="rounded-[18px] border border-line bg-bg/55 p-4"><div className="mb-1.5 flex items-center gap-2"><Lightbulb size={13} className="text-[#c69335]" /><span className="eyebrow">Example {index + 1}</span>{example.scene && <span className="chip !px-2 !py-0.5 !text-[9px]">{example.scene}</span>}</div><p className="text-[14px] font-medium leading-relaxed text-ink">{example.en}</p><p className="mt-1.5 text-xs leading-relaxed text-muted">{example.zh}</p>{example.pronunciation_tip && <p className="mt-2 text-[10px] text-forest"><Volume2 size={11} className="mr-1 inline" />{example.pronunciation_tip}</p>}</div>)}
                  <div className="grid grid-cols-2 gap-3">
                    {card.payload.collocations?.length ? <div className="card-flat p-3.5"><div className="eyebrow mb-2">Collocations</div>{card.payload.collocations.slice(0, 3).map((item, index) => <div key={index} className="mb-1.5 text-xs"><b>{item.phrase}</b> <span className="text-muted">· {item.zh}</span></div>)}</div> : null}
                    {card.payload.idiom_note ? <div className="card-flat p-3.5"><div className="eyebrow mb-2">Idiom note</div><p className="text-xs leading-relaxed text-muted">{card.payload.idiom_note}</p></div> : null}
                    {card.payload.roots_affixes?.length ? <div className="card-flat p-3.5"><div className="eyebrow mb-2">Roots & affixes</div>{card.payload.roots_affixes.slice(0, 4).map((item, index) => <div key={index} className="mb-1.5 text-xs"><b className="text-forest">{item.morpheme}</b> <span className="text-muted">· {item.role} · {item.meaning}</span></div>)}</div> : null}
                    {card.payload.related_terms?.length ? <div className="card-flat p-3.5"><div className="eyebrow mb-2">Related terms</div>{card.payload.related_terms.slice(0, 4).map((item, index) => <div key={index} className="mb-1.5 text-xs"><b>{item.term}</b> <span className="text-muted">· {item.zh}</span></div>)}</div> : null}
                  </div>
                </div>
                <div className="border-t border-line bg-panel px-4 py-3"><div className="mb-2 text-center text-[10px] text-muted">这次回想有多轻松？<span className="ml-2 hidden xl:inline">按 <Kbd>0</Kbd>–<Kbd>5</Kbd> 也可以评分</span></div><div className="grid grid-cols-6 gap-1.5">{ratings.map((rating) => <button key={rating.q} disabled={submitting !== null} onClick={() => void submit(rating.q)} className="group rounded-[14px] border border-line bg-bg/60 px-1 py-2 text-center transition hover:-translate-y-0.5 hover:border-transparent hover:text-white disabled:opacity-40" style={{ backgroundColor: submitting === rating.q ? rating.color : undefined, color: submitting === rating.q ? "white" : undefined }} onMouseEnter={(event) => { event.currentTarget.style.backgroundColor = rating.color; event.currentTarget.style.color = "white"; }} onMouseLeave={(event) => { if (submitting !== rating.q) { event.currentTarget.style.backgroundColor = ""; event.currentTarget.style.color = ""; } }}><span className="block font-mono text-[15px] font-bold">{rating.q}</span><span className="block text-[10px] font-semibold">{rating.label}</span><span className="block text-[8px] uppercase tracking-wider opacity-55">{rating.hint}</span></button>)}</div></div>
              </div>
            </div>
          </div>
          {lastResult && <div className="mt-4 flex items-center justify-center gap-2 text-[11px] text-muted animate-fade-up"><Sparkles size={12} className="text-coral" /> 上一张：EF {lastResult.ease_factor.toFixed(2)} · 下次间隔 {lastResult.interval_days} 天</div>}
        </div>
      )}
    </div>
  );
}

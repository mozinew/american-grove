import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, BookMarked, Check, CheckCircle2, ChevronRight, FileText, Flag, Headphones, LoaderCircle, Pause, Play, Plus, Repeat2, RotateCcw, Sparkles, Trash2, Volume2, WandSparkles } from "lucide-react";
import { api, assetTypeLabel, formatMs, mediaUrl, toApiError } from "../lib/api";
import type { AbSegmentDto, AssetDto, EntryType, ExpandCardOutput, LessonDetailDto } from "../types";
import { Kbd, Spinner, type ToastData } from "../components/Ui";

interface Props { lessonId: number; onBack: () => void; notify: (message: string, tone?: ToastData["tone"]) => void; onDataChanged: () => Promise<void>; onOpenSettings: () => void }

export function LessonView({ lessonId, onBack, notify, onDataChanged, onOpenSettings }: Props) {
  const [detail, setDetail] = useState<LessonDetailDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [selectedAssetId, setSelectedAssetId] = useState<number | null>(null);
  const [currentMs, setCurrentMs] = useState(0);
  const [durationMs, setDurationMs] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [pointA, setPointA] = useState<number | null>(null);
  const [pointB, setPointB] = useState<number | null>(null);
  const [looping, setLooping] = useState(false);
  const [activeSegmentId, setActiveSegmentId] = useState<number | null>(null);
  const [selectedText, setSelectedText] = useState("");
  const [query, setQuery] = useState("");
  const [entryType, setEntryType] = useState<EntryType>("phrase");
  const [context, setContext] = useState("");
  const [aiLoading, setAiLoading] = useState(false);
  const [aiResult, setAiResult] = useState<ExpandCardOutput | null>(null);
  const [aiError, setAiError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const mediaRef = useRef<HTMLMediaElement | null>(null);
  const activeSegmentRef = useRef<number | null>(null);
  const selectedAssetIdRef = useRef<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const next = await api.lesson(lessonId);
      setDetail(next);
      setSelectedAssetId((previous) => previous && next.assets.some((item) => item.id === previous) ? previous : next.assets[0]?.id ?? null);
      setAiResult(null); setAiError(null); setSelectedText(""); setContext(""); setQuery("");
    } catch (error) { notify(toApiError(error).message, "error"); } finally { setLoading(false); }
  }, [lessonId, notify]);
  useEffect(() => { void load(); }, [load]);

  const selectedAsset = useMemo(() => detail?.assets.find((item) => item.id === selectedAssetId) ?? null, [detail, selectedAssetId]);
  const playable = selectedAsset?.asset_type === "audio" || selectedAsset?.asset_type === "video" ? selectedAsset : null;
  const subtitleText = useMemo(() => detail?.assets.find((item) => item.asset_type === "subtitle")?.extracted_text ?? "", [detail]);
  const segments = useMemo(() => detail?.segments.filter((item) => item.asset_id === selectedAssetId) ?? [], [detail, selectedAssetId]);

  useEffect(() => {
    activeSegmentRef.current = activeSegmentId;
    selectedAssetIdRef.current = selectedAssetId;
  }, [activeSegmentId, selectedAssetId]);

  useEffect(() => {
    setPointA(null); setPointB(null); setLooping(false); setActiveSegmentId(null); setCurrentMs(0); setPlaying(false);
    setDurationMs(playable?.duration_ms ?? 0);
  }, [selectedAssetId]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!looping || pointB === null) return;
    let frame = 0;
    const tick = () => {
      const media = mediaRef.current;
      if (media && looping && pointB !== null) {
        const position = media.currentTime * 1000;
        if (position >= pointB - 6 || position < (pointA ?? 0) - 120) {
          media.currentTime = (pointA ?? 0) / 1000;
          void media.play().catch(() => {});
          const activeId = activeSegmentRef.current;
          const assetId = selectedAssetIdRef.current;
          if (activeId !== null) {
            void api.abIncrement(activeId).then((repeatCount) => {
              setDetail((previous) => previous ? { ...previous, segments: previous.segments.map((segment) => segment.id === activeId ? { ...segment, repeat_count: repeatCount } : segment) } : previous);
            }).catch(() => {});
          }
          void assetId;
        }
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [looping, pointA, pointB]);

  const captureSelection = () => {
    const text = window.getSelection()?.toString().replace(/\s+/g, " ").trim() ?? "";
    if (text.length > 1) setSelectedText(text.slice(0, 500));
  };

  const setA = useCallback(() => {
    const media = mediaRef.current;
    if (!media) { notify("请先选择一个音频或视频素材。", "info"); return; }
    const nextA = Math.round(media.currentTime * 1000);
    setPointA(nextA);
    if (pointB !== null && pointB <= nextA + 200) { setPointB(null); setLooping(false); setActiveSegmentId(null); }
  }, [notify, pointB]);

  const setB = useCallback(async () => {
    const media = mediaRef.current;
    if (!media || !selectedAsset) { notify("请先选择一个音频或视频素材。", "info"); return; }
    if (pointA === null) { notify("先按 A 标记片段起点，再按 B 设置终点。", "info"); return; }
    const nextB = Math.round(media.currentTime * 1000);
    if (nextB <= pointA + 200) { notify("B 点需要在 A 点之后至少 0.2 秒。", "error"); return; }
    try {
      const segment = await api.abCreate(selectedAsset.id, pointA, nextB);
      setPointB(nextB); setActiveSegmentId(segment.id); setLooping(true);
      setDetail((previous) => previous ? { ...previous, segments: [segment, ...previous.segments] } : previous);
      media.currentTime = pointA / 1000;
      await media.play().catch(() => {});
      notify(`AB 片段已保存并开始循环：${formatMs(pointA)} – ${formatMs(nextB)}`, "success");
    } catch (error) { notify(toApiError(error).message, "error"); }
  }, [notify, pointA, selectedAsset]);

  const replay = useCallback(() => {
    const media = mediaRef.current;
    if (!media || pointA === null || pointB === null) { notify("先设置 A / B 两点，再按 R 复读。", "info"); return; }
    media.currentTime = pointA / 1000;
    setLooping(true);
    void media.play().catch(() => {});
  }, [notify, pointA, pointB]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const element = event.target as HTMLElement | null;
      if (element && (["INPUT", "TEXTAREA", "SELECT"].includes(element.tagName) || element.isContentEditable)) return;
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const key = event.key.toLowerCase();
      if (key === "a") { event.preventDefault(); setA(); }
      if (key === "b") { event.preventDefault(); void setB(); }
      if (key === "r") { event.preventDefault(); replay(); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [replay, setA, setB]);

  function togglePlay() {
    const media = mediaRef.current;
    if (!media) return;
    if (media.paused) void media.play().catch(() => {}); else media.pause();
  }

  async function chooseSegment(segment: AbSegmentDto) {
    setPointA(segment.start_ms); setPointB(segment.end_ms); setActiveSegmentId(segment.id); setLooping(true);
    const media = mediaRef.current;
    if (media) { media.currentTime = segment.start_ms / 1000; await media.play().catch(() => {}); }
  }

  async function deleteSegment(segment: AbSegmentDto) {
    try {
      await api.abDelete(segment.id);
      setDetail((previous) => previous ? { ...previous, segments: previous.segments.filter((item) => item.id !== segment.id) } : previous);
      if (activeSegmentId === segment.id) { setActiveSegmentId(null); setLooping(false); setPointA(null); setPointB(null); }
      notify("已删除这个 AB 片段。", "info");
    } catch (error) { notify(toApiError(error).message, "error"); }
  }

  async function toggleCompleted() {
    if (!detail) return;
    setSaving(true);
    try {
      const lesson = await api.setLessonCompleted(detail.lesson.id, !detail.lesson.is_completed);
      setDetail({ ...detail, lesson });
      await onDataChanged();
      notify(lesson.is_completed ? "这一课已标记完成，继续向前生长。" : "已恢复为学习中。", "success");
    } catch (error) { notify(toApiError(error).message, "error"); } finally { setSaving(false); }
  }

  function useSelectionForCard(asContextOnly = false) {
    if (!selectedText) return;
    if (asContextOnly) { setContext(selectedText); return; }
    const words = selectedText.split(/\s+/);
    if (words.length <= 5) { setQuery(selectedText.replace(/^[\p{P}]+|[\p{P}]+$/gu, "")); setEntryType(words.length === 1 ? "word" : "phrase"); setContext(subtitleText || selectedText); }
    else { setContext(selectedText); if (!query) notify("已把所选句子填入语境，再输入要学习的词或短语。", "info"); }
  }

  async function expandCard() {
    const term = query.trim();
    if (!term) { notify("请输入想学习的单词或短语。", "info"); return; }
    setAiLoading(true); setAiError(null); setAiResult(null);
    try {
      const result = await api.expandCard(term, entryType, context.trim() || null, detail?.lesson.id ?? null);
      setAiResult(result);
      await onDataChanged();
      notify(result.created ? "新词卡已种下，并加入今日复习。" : `词卡已存在，已合并到原卡，SM-2 进度保持不变。`, "success");
    } catch (error) { const parsed = toApiError(error); setAiError(parsed.message); notify(parsed.message, "error"); } finally { setAiLoading(false); }
  }

  if (loading) return <div className="grid h-[70vh] place-items-center text-muted"><div className="text-center"><Spinner size={26} /><div className="mt-3 text-xs">正在打开课程…</div></div></div>;
  if (!detail) return <div className="card p-8 text-center"><p className="text-sm text-muted">没有找到这一课。</p><button className="btn-secondary mt-4" onClick={onBack}><ArrowLeft size={15} /> 返回课程</button></div>;
  const selectedTextContent = selectedAsset?.extracted_text ?? "";
  const bars = [22, 38, 28, 54, 44, 68, 36, 58, 74, 48, 62, 32, 52, 70, 42, 60, 30, 46, 64, 40, 56, 26, 48, 36];

  return (
    <div className="page-enter">
      <div className="mb-5 flex items-center gap-3"><button className="icon-btn border border-line bg-panel" onClick={onBack}><ArrowLeft size={17} /></button><div className="min-w-0 flex-1"><div className="eyebrow truncate">{detail.series_title} <ChevronRight size={10} className="mx-1 inline" /> {detail.level_title}</div><h1 className="display mt-1 truncate text-[27px] font-semibold tracking-[-.02em]">{detail.lesson.title}</h1></div><button onClick={() => void toggleCompleted()} disabled={saving} className={detail.lesson.is_completed ? "btn-secondary !border-forest/30 !bg-forest-soft !text-forest" : "btn-primary"}>{saving ? <Spinner size={14} /> : detail.lesson.is_completed ? <CheckCircle2 size={16} /> : <Check size={16} />}{detail.lesson.is_completed ? "已完成" : "标记完成"}</button></div>

      <section className="card overflow-hidden">
        <div className="flex flex-wrap items-center gap-2 border-b border-line px-5 py-3">
          <span className="eyebrow mr-1">Lesson assets</span>
          {detail.assets.map((asset) => <button key={asset.id} onClick={() => setSelectedAssetId(asset.id)} className={`rounded-full px-3 py-1.5 text-[11px] font-semibold transition ${selectedAssetId === asset.id ? "bg-forest text-white" : "bg-panel-2 text-muted hover:text-ink"}`}>{asset.asset_type === "audio" ? <Headphones size={12} className="mr-1 inline" /> : asset.asset_type === "video" ? <Play size={11} className="mr-1 inline" /> : <FileText size={12} className="mr-1 inline" />}{assetTypeLabel[asset.asset_type] ?? asset.asset_type}</button>)}
        </div>

        {playable ? (
          <div>
            <div className="relative bg-[#10291e]">
              {playable.asset_type === "video" ? (
                <video key={playable.id} ref={(element) => { mediaRef.current = element; }} src={mediaUrl(playable.file_path)} controls playsInline className="max-h-[360px] w-full bg-black object-contain" onLoadedMetadata={(event) => { const value = event.currentTarget.duration; if (Number.isFinite(value)) setDurationMs(Math.round(value * 1000)); }} onTimeUpdate={(event) => setCurrentMs(Math.round(event.currentTarget.currentTime * 1000))} onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => setPlaying(false)} />
              ) : (
                <audio key={playable.id} ref={(element) => { mediaRef.current = element; }} src={mediaUrl(playable.file_path)} onLoadedMetadata={(event) => { const value = event.currentTarget.duration; if (Number.isFinite(value)) setDurationMs(Math.round(value * 1000)); }} onTimeUpdate={(event) => setCurrentMs(Math.round(event.currentTarget.currentTime * 1000))} onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => { setPlaying(false); if (!looping) setCurrentMs(durationMs); }} />
              )}
              {playable.asset_type === "audio" && (
                <div className="relative flex min-h-[154px] items-center gap-5 overflow-hidden px-6 py-5 text-white">
                  <div className="pointer-events-none absolute inset-0 opacity-20 paper-grain" /><div className="pointer-events-none absolute -right-8 -top-24 h-64 w-64 rounded-full border border-white/10" />
                  <button onClick={togglePlay} className="relative grid h-14 w-14 shrink-0 place-items-center rounded-full bg-[#f6f1e4] text-forest-deep shadow-lg transition hover:scale-105">{playing ? <Pause size={22} fill="currentColor" /> : <Play size={22} fill="currentColor" className="ml-0.5" />}</button>
                  <div className="relative min-w-0 flex-1"><div className="mb-2 flex items-center justify-between text-[10px] uppercase tracking-[.18em] text-white/55"><span><Volume2 size={12} className="mr-1 inline" /> US audio lesson</span><span className="font-mono">{formatMs(currentMs)} / {formatMs(durationMs)}</span></div><div className="flex h-12 items-center gap-[3px]">{[...bars, ...bars].slice(0, Math.max(32, bars.length)).map((height, index) => <span key={index} className={`w-1 flex-1 rounded-full transition-all duration-300 ${playing && index / bars.length <= currentMs / Math.max(1, durationMs) * 1.5 ? "bg-[#f3a08c]" : "bg-white/20"}`} style={{ height: `${height}%` }} />)}</div><input aria-label="播放进度" type="range" min={0} max={Math.max(1, durationMs)} value={Math.min(currentMs, durationMs)} onChange={(event) => { const next = Number(event.target.value); if (mediaRef.current) mediaRef.current.currentTime = next / 1000; setCurrentMs(next); }} className="mt-3 h-1 w-full cursor-pointer accent-[#ee927d]" /></div>
                </div>
              )}
            </div>
            <div className="border-t border-line px-5 py-4">
              <div className="flex flex-wrap items-center gap-2">
                <span className="eyebrow mr-1">AB shadowing</span>
                <button onClick={setA} className="btn-secondary !rounded-xl !px-3 !py-1.5 !text-xs"><Kbd>A</Kbd> 设为起点</button>
                <button onClick={() => void setB()} className="btn-secondary !rounded-xl !px-3 !py-1.5 !text-xs"><Kbd>B</Kbd> 设为终点并循环</button>
                <button onClick={replay} className="btn-secondary !rounded-xl !px-3 !py-1.5 !text-xs"><Kbd>R</Kbd> 重播</button>
                <div className="ml-auto flex items-center gap-2 font-mono text-[11px]"><span className="rounded-lg bg-forest-soft px-2 py-1 font-semibold text-forest">A {pointA === null ? "—" : formatMs(pointA)}</span><span className="text-muted">→</span><span className="rounded-lg bg-coral-soft px-2 py-1 font-semibold text-coral">B {pointB === null ? "—" : formatMs(pointB)}</span>{looping && <span className="chip-green animate-pulse"><Repeat2 size={12} /> 循环中</span>}</div>
              </div>
              {segments.length > 0 && <div className="mt-3 flex flex-wrap gap-2 border-t border-line pt-3">{segments.map((segment) => <div key={segment.id} className={`group flex items-center overflow-hidden rounded-full border text-[10px] transition ${activeSegmentId === segment.id ? "border-coral/50 bg-coral-soft text-coral" : "border-line bg-panel-2 text-muted hover:text-ink"}`}><button onClick={() => void chooseSegment(segment)} className="flex items-center gap-1.5 py-1.5 pl-3 pr-2"><RotateCcw size={11} /><span className="font-mono">{formatMs(segment.start_ms)} – {formatMs(segment.end_ms)}</span><span className="opacity-60">×{segment.repeat_count}</span></button><button onClick={() => void deleteSegment(segment)} className="py-1.5 pl-1 pr-2.5 opacity-40 hover:opacity-100"><Trash2 size={11} /></button></div>)}</div>}
            </div>
          </div>
        ) : selectedTextContent ? (
          <div className="bg-bg/40 p-6"><div className="mb-3 flex items-center gap-2 text-xs font-semibold text-muted"><FileText size={15} /> {assetTypeLabel[selectedAsset?.asset_type ?? "text"] ?? "文本"} 正文</div><div className="max-h-[280px] overflow-y-auto whitespace-pre-line rounded-2xl border border-line bg-panel p-5 text-[14px] leading-[1.9] text-ink/90 transcript-text" onMouseUp={captureSelection}>{selectedTextContent}</div></div>
        ) : <div className="p-10 text-center text-sm text-muted">这个素材没有可显示的文本。</div>}
      </section>

      <div className="mt-5 grid grid-cols-[1.02fr_.98fr] gap-5">
        <section className="card min-h-[360px] p-5">
          <div className="mb-4 flex items-center justify-between"><div><div className="eyebrow">Listening transcript</div><h3 className="display mt-1 text-lg font-semibold">听见，也看见</h3></div>{selectedText && <span className="chip-coral">已选词句</span>}</div>
          {subtitleText ? <div className="transcript-text rounded-2xl bg-bg/60 p-4 text-[14px] text-ink/90" onMouseUp={captureSelection}>{subtitleText}</div> : <div className="rounded-2xl border border-dashed border-line p-6 text-center text-xs leading-relaxed text-muted">本课还没有字幕正文。{selectedTextContent ? "可以在上方文档正文中拖动选择词句。" : "导入 SRT / VTT 字幕后会自动显示在这里。"}</div>}
          {selectedText ? (
            <div className="mt-4 rounded-[18px] border border-coral/25 bg-coral-soft/60 p-3.5 animate-fade-up"><div className="mb-1 flex items-center justify-between"><span className="eyebrow !text-coral">Selection</span><button onClick={() => setSelectedText("")} className="text-[10px] text-muted hover:text-ink">清除</button></div><p className="line-clamp-3 text-xs leading-relaxed text-ink/80">{selectedText}</p><div className="mt-3 flex gap-2"><button onClick={() => useSelectionForCard(false)} className="btn-primary !px-3 !py-1.5 !text-[11px]"><Sparkles size={12} /> 做成词卡</button><button onClick={() => useSelectionForCard(true)} className="btn-secondary !px-3 !py-1.5 !text-[11px]">作为语境</button></div></div>
          ) : <p className="mt-3 flex items-center gap-1.5 text-[10px] text-muted"><BookMarked size={12} /> 在字幕或文档正文中拖动选择一个词、短语或句子。</p>}
          <div className="mt-4 rounded-[18px] bg-forest-soft/60 p-3.5"><div className="mb-2 flex items-center gap-2 text-[11px] font-semibold text-forest"><WandSparkles size={14} /> 复习奖励提示</div><p className="text-[11px] leading-relaxed text-muted">专注计时期间完成至少 5 次词卡复习，或保存 2 个 AB 复读片段，结算时额外获得 <b className="text-coral">+3 能量</b>。</p></div>
        </section>

        <section className="card flex min-h-[420px] flex-col overflow-hidden">
          <div className="relative bg-[#173d2a] px-5 py-5 text-[#f7f3e7]"><div className="absolute inset-0 opacity-20 paper-grain" /><div className="relative"><div className="flex items-center justify-between"><div><div className="text-[9px] font-bold uppercase tracking-[.22em] text-[#a9c4b2]">AI word studio</div><h3 className="display mt-1 text-[21px] font-semibold">把此刻的表达留下</h3></div><span className="grid h-10 w-10 place-items-center rounded-2xl bg-white/10 text-[#f4aa96]"><Sparkles size={18} /></span></div><p className="mt-2 max-w-sm text-[11px] leading-relaxed text-[#b9cdbf]">母语级美语扩展：音标、语域、词根与习语、搭配、例句与检索提示。重复词条会保留你的 SM-2 进度。</p></div></div>
          <div className="flex flex-1 flex-col p-5">
            <label className="setting-label">单词 / 短语 / 俚语</label>
            <div className="flex gap-2"><input className="input flex-1" value={query} onChange={(event) => setQuery(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter" && !aiLoading) void expandCard(); }} placeholder="例如：cut someone some slack" /><button className="btn-primary !rounded-2xl !px-4" onClick={() => void expandCard()} disabled={aiLoading}>{aiLoading ? <Spinner size={16} /> : <WandSparkles size={16} />}</button></div>
            <div className="mt-3 grid grid-cols-3 gap-1 rounded-2xl bg-panel-2 p-1">{([["word", "单词"], ["phrase", "短语"], ["slang", "俚语"]] as [EntryType, string][]).map(([value, label]) => <button key={value} onClick={() => setEntryType(value)} className={`rounded-xl py-2 text-[11px] font-semibold transition ${entryType === value ? "bg-panel text-forest shadow-sm" : "text-muted hover:text-ink"}`}>{label}</button>)}</div>
            <label className="setting-label mt-4">语境原句 <span className="font-normal text-muted">（可选，可来自划词）</span></label>
            <textarea className="input min-h-[76px] resize-none !text-xs !leading-relaxed" value={context} onChange={(event) => setContext(event.target.value)} placeholder="He had a rough week, so cut him some slack." />
            {aiError && <div className="mt-3 rounded-2xl border border-coral/25 bg-coral-soft p-3 text-[11px] leading-relaxed text-coral"><div>{aiError}</div>{(aiError.includes("API key") || aiError.includes("Keychain")) && <button onClick={onOpenSettings} className="mt-2 font-bold underline">前往设置配置 API Key →</button>}</div>}
            {aiResult ? (
              <div className="mt-4 flex-1 animate-fade-up rounded-[20px] border border-line bg-bg/50 p-4">
                <div className="flex items-start justify-between gap-2"><div><div className="display text-[21px] font-semibold leading-none">{aiResult.payload.term ?? query}</div><div className="mt-2 flex items-center gap-2 font-mono text-[11px] text-forest">{aiResult.payload.phonetic_us}<span className="chip !px-2 !py-0.5 !text-[9px]">{aiResult.payload.register ?? "neutral"}</span></div></div><span className={aiResult.created ? "chip-green" : "chip-coral"}>{aiResult.created ? <Plus size={11} /> : <Check size={11} />}{aiResult.created ? "新词卡" : "已合并"}</span></div>
                <ol className="mt-4 space-y-1.5">{aiResult.payload.meanings_zh?.slice(0, 3).map((meaning, index) => <li key={index} className="flex gap-2 text-xs leading-relaxed"><span className="font-mono text-[10px] text-coral">0{index + 1}</span><span>{meaning}</span></li>)}</ol>
                {aiResult.payload.examples?.[0] && <div className="mt-4 rounded-2xl border border-line bg-panel p-3"><p className="text-[12px] font-medium leading-relaxed text-ink">{aiResult.payload.examples[0].en}</p><p className="mt-1 text-[11px] leading-relaxed text-muted">{aiResult.payload.examples[0].zh}</p>{aiResult.payload.examples[0].pronunciation_tip && <p className="mt-2 text-[10px] text-forest">连读提示 · {aiResult.payload.examples[0].pronunciation_tip}</p>}</div>}
                <div className="mt-3 flex items-center gap-1.5 text-[10px] text-muted"><CheckCircle2 size={12} className="text-forest" /> 已写入词库 · 下次复习 {aiResult.created ? "现在" : "沿用原计划"}</div>
              </div>
            ) : !aiLoading && <div className="mt-4 flex flex-1 flex-col items-center justify-center rounded-[20px] border border-dashed border-line px-4 py-7 text-center"><div className="grid h-11 w-11 place-items-center rounded-2xl bg-forest-soft text-forest"><BookMarked size={19} /></div><div className="mt-3 text-xs font-semibold">还没有生成词卡</div><p className="mt-1 max-w-[230px] text-[10px] leading-relaxed text-muted">输入词句并点击星标按钮。AI 返回的 JSON 会经过严格校验，格式不正确时不会写入词库。</p></div>}
            {!aiResult && aiLoading && <div className="mt-4 flex flex-1 flex-col items-center justify-center text-center text-muted"><LoaderCircle size={24} className="animate-spin text-forest" /><div className="mt-2 text-xs">教练正在查词源、听语气、写例句…</div></div>}
          </div>
        </section>
      </div>
      <div className="mt-4 flex items-center gap-4 rounded-2xl border border-line bg-panel/60 px-4 py-3 text-[11px] text-muted"><Flag size={14} className="text-coral" /><span>快捷键</span><span className="flex items-center gap-1"><Kbd>A</Kbd> 设起点</span><span className="flex items-center gap-1"><Kbd>B</Kbd> 设终点并循环</span><span className="flex items-center gap-1"><Kbd>R</Kbd> 重播片段</span><span className="ml-auto">AB 进度与片段自动保存到本机 SQLite</span></div>
    </div>
  );
}

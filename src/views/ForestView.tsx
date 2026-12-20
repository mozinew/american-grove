import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Award, CheckCircle2, Flame, Leaf, Pause, Play, RotateCcw, Sparkles, Sprout, Timer, Trees, Trophy, Zap } from "lucide-react";
import { api, formatDate, formatDuration, speciesStyle, toApiError } from "../lib/api";
import type { CompleteFocusOutput, ForestOverview } from "../types";
import { TreeArt } from "../components/TreeArt";
import { EmptyState, Kbd, PageHeader, ProgressBar, Spinner, type ToastData } from "../components/Ui";

const durationOptions = [{ sec: 1500, label: "25 分钟", hint: "经典番茄" }, { sec: 900, label: "15 分钟", hint: "轻专注" }, { sec: 300, label: "5 分钟", hint: "快速开始" }, { sec: 60, label: "1 分钟", hint: "体验模式" }];

export function ForestView({ notify, onDataChanged }: { notify: (message: string, tone?: ToastData["tone"]) => void; onDataChanged: () => Promise<void> }) {
  const [overview, setOverview] = useState<ForestOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [duration, setDuration] = useState(1500);
  const [session, setSession] = useState<ForestOverview["active_session"]>(null);
  const [remaining, setRemaining] = useState(1500);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<CompleteFocusOutput | null>(null);
  const [busy, setBusy] = useState(false);
  const completingRef = useRef(false);

  const completeSession = useCallback(async (sessionId: number) => {
    if (completingRef.current) return;
    completingRef.current = true; setBusy(true);
    try {
      const output = await api.focusComplete(sessionId);
      setResult(output); setSession(null); setRunning(false); setRemaining(0);
      const next = await api.forest(); setOverview(next);
      await onDataChanged();
      notify(output.newly_matured ? `${output.title_badge}！这棵树已经长成。` : `专注完成，获得 ${output.total_granted} 点能量。`, "success");
    } catch (error) { notify(toApiError(error).message, "error"); } finally { completingRef.current = false; setBusy(false); }
  }, [notify, onDataChanged]);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const next = await api.forest(); setOverview(next);
      if (next.active_session) {
        const elapsed = Math.max(0, Math.floor(Date.now() / 1000) - next.active_session.started_at);
        const left = Math.max(0, next.active_session.duration_sec - elapsed);
        setSession(next.active_session); setDuration(next.active_session.duration_sec); setRemaining(left); setRunning(left > 0);
        if (left <= 0) void completeSession(next.active_session.session_id);
      } else { setSession(null); setRunning(false); setRemaining(duration); }
    } catch (error) { notify(toApiError(error).message, "error"); } finally { setLoading(false); }
  }, [completeSession, duration, notify]);
  useEffect(() => { void load(); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!running || !session) return;
    const timer = window.setInterval(() => {
      setRemaining((previous) => {
        if (previous <= 1) { window.clearInterval(timer); void completeSession(session.session_id); return 0; }
        return previous - 1;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [running, session, completeSession]);

  async function startFocus() {
    if (!overview?.growing) { notify("先在下方选择一棵树苗种下，再开始专注。", "info"); return; }
    setBusy(true); setResult(null);
    try {
      const started = await api.focusStart(overview.growing.id, null, duration);
      setSession({ session_id: started.session_id, tree_id: started.tree_id, lesson_id: null, duration_sec: duration, started_at: started.started_at });
      setRemaining(duration); setRunning(true); notify("专注时段开始。去听一节课、做几张词卡，或安静地完成手头的事。", "success");
    } catch (error) { notify(toApiError(error).message, "error"); await load(); } finally { setBusy(false); }
  }

  async function plant(speciesId: string) {
    setBusy(true);
    try { const tree = await api.plantTree(speciesId); const next = await api.forest(); setOverview(next); setResult(null); setRemaining(duration); await onDataChanged(); notify(`已种下${tree.name_zh}，从第一段专注开始陪它生长。`, "success"); } catch (error) { notify(toApiError(error).message, "error"); } finally { setBusy(false); }
  }

  const growing = overview?.growing ?? null;
  const species = overview?.species ?? [];
  const activeSpecies = species.find((item) => item.id === growing?.species_id);
  const energyPercent = growing ? Math.min(100, growing.energy_current / growing.energy_required * 100) : 0;
  const ringPercent = session ? remaining / Math.max(1, session.duration_sec) * 100 : 100;
  const selectedOption = useMemo(() => durationOptions.find((item) => item.sec === duration) ?? durationOptions[0], [duration]);

  if (loading) return <div className="grid h-[70vh] place-items-center text-muted"><div className="text-center"><Spinner size={26} /><div className="mt-3 text-xs">正在走进森林…</div></div></div>;

  return (
    <div className="page-enter">
      <PageHeader eyebrow="Focus forest · Pomodoro" title="专注森林" description="每完成一段专注获得 10 点基础能量；期间复习 5 张词卡或保存 2 个 AB 复读片段，再奖励 3 点能量。能量会让树苗长成独一无二的森林。" action={<div className="flex items-center gap-2"><span className="chip-green"><Trees size={13} /> {overview?.history.length ?? 0} 棵成树</span><span className="chip-coral"><Flame size={13} /> +10 / 次专注</span></div>} />

      {result && (
        <div className="mb-5 overflow-hidden rounded-[26px] border border-forest/25 bg-gradient-to-r from-forest-soft via-panel to-[#fff4e6] animate-fade-up">
          <div className="flex items-center gap-5 p-5"><div className="grid h-14 w-14 shrink-0 place-items-center rounded-[20px] bg-forest text-white"><Trophy size={25} /></div><div className="min-w-0 flex-1"><div className="flex items-center gap-2"><span className="eyebrow !text-forest">Focus complete</span>{result.newly_matured && <span className="chip-coral"><Sparkles size={11} /> 新长成 · {result.title_badge}</span>}</div><h3 className="display mt-1 text-[21px] font-semibold">{result.newly_matured ? "恭喜，你的树已经枝繁叶茂。" : `专注完成，${result.species_id} 又长大了一点。`}</h3><div className="mt-2 flex flex-wrap gap-2 text-[11px]"><span className="chip-green">基础 +{result.base_energy}</span><span className={result.bonus_energy > 0 ? "chip-coral" : "chip"}>复习/AB 奖励 +{result.bonus_energy}</span><span className="chip">本时段复习 {result.reviews_in_window} · AB {result.ab_segments_in_window}</span></div></div><div className="text-right"><div className="display text-[32px] font-semibold text-forest">+{result.total_granted}</div><div className="text-[10px] text-muted">总能量</div></div></div>
        </div>
      )}

      <section className="relative overflow-hidden rounded-[30px] border border-line bg-panel shadow-card">
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-44 bg-gradient-to-t from-forest-soft/60 to-transparent" />
        <div className="relative grid grid-cols-[1.05fr_.95fr] items-center gap-4 px-7 py-6">
          <div className="relative mx-auto h-[290px] w-[290px]">
            <div className="absolute inset-4 rounded-full border border-dashed border-forest/20" /><div className="absolute inset-9 rounded-full bg-forest-soft/50 blur-sm" />
            {growing ? <TreeArt speciesId={growing.species_id} growth={.42 + energyPercent / 100 * .58} className={`relative h-full w-full drop-shadow-lg ${running ? "animate-sway" : "animate-float"}`} /> : <div className="relative grid h-full w-full place-items-center"><div className="grid h-24 w-24 place-items-center rounded-full border border-dashed border-line bg-panel-2 text-muted"><Sprout size={36} strokeWidth={1.3} /></div><span className="absolute bottom-10 text-xs text-muted">一块等待播种的空地</span></div>}
            {growing && <div className="absolute right-0 top-2 rounded-full border border-line bg-panel/90 px-3 py-1.5 text-[10px] font-semibold text-forest shadow-sm backdrop-blur"><Award size={12} className="mr-1 inline" />{growing.title_badge}</div>}
          </div>
          <div className="relative">
            <div className="eyebrow">Your growing tree</div>
            {growing ? <><h2 className="display mt-1.5 text-[32px] font-semibold leading-tight">{growing.name_zh} <span className="text-base font-normal text-muted">{growing.name_en}</span></h2><p className="mt-1 text-xs text-muted">已陪伴你完成 {growing.pomodoro_count} 次专注 · {growing.energy_current} / {growing.energy_required} 能量</p><ProgressBar value={energyPercent} className="mt-4" /><div className="mt-2 flex justify-between text-[10px] text-muted"><span>破土</span><span>抽枝</span><span>舒展</span><span>{activeSpecies?.title_badge ?? "长成"}</span></div></> : <><h2 className="display mt-1.5 text-[32px] font-semibold leading-tight">为下一段专注<br />选一棵树</h2><p className="mt-2 text-xs leading-relaxed text-muted">森林里的上一棵树已经成熟。从下方五档树种中选择新伙伴，它会从零能量开始生长。</p></>}

            <div className="mt-6 flex items-center gap-5 rounded-[24px] border border-line bg-bg/55 p-4">
              <div className="relative grid h-[104px] w-[104px] shrink-0 place-items-center rounded-full" style={{ background: `conic-gradient(var(--coral) ${ringPercent}%, var(--panel-2) 0)` }}><div className="grid h-[90px] w-[90px] place-items-center rounded-full bg-panel text-center"><div><Timer size={16} className="mx-auto mb-1 text-coral" /><div className="font-mono text-[22px] font-semibold leading-none tabular-nums">{formatDuration(remaining)}</div><div className="mt-1 text-[8px] uppercase tracking-[.17em] text-muted">{running ? "focusing" : session ? "paused" : "ready"}</div></div></div></div>
              <div className="min-w-0 flex-1">
                {session ? <><div className="text-xs font-semibold">{running ? "正在专注 · 让树安静生长" : "计时暂停 · 树还在等你"}</div><p className="mt-1 text-[10px] leading-relaxed text-muted">此刻完成的词卡复习与 AB 复读都会计入奖励窗口。</p><div className="mt-3 flex gap-2"><button className="btn-primary !px-4 !py-2" onClick={() => setRunning((value) => !value)}>{running ? <Pause size={14} /> : <Play size={14} fill="currentColor" />}{running ? "暂停" : "继续"}</button><button className="btn-ghost !px-3" onClick={() => setRunning(false)}><RotateCcw size={13} /> 暂停计时</button></div></> : <><div className="text-xs font-semibold">选择专注时长</div><div className="mt-2 flex flex-wrap gap-1.5">{durationOptions.map((option) => <button key={option.sec} disabled={!!session || busy} onClick={() => { setDuration(option.sec); setRemaining(option.sec); }} className={`rounded-xl px-2.5 py-1.5 text-[10px] font-semibold transition ${duration === option.sec ? "bg-forest text-white" : "border border-line bg-panel text-muted hover:text-ink"}`}>{option.label}</button>)}</div><button onClick={() => void startFocus()} disabled={busy || !growing} className="btn-primary mt-4 !w-full">{busy ? <Spinner size={15} /> : <Play size={15} fill="currentColor" />}{growing ? `开始 ${selectedOption.label}专注` : "请先选择并种下一棵树"}</button></>}
              </div>
            </div>
          </div>
        </div>
        <div className="relative flex flex-wrap items-center gap-4 border-t border-line bg-panel-2/35 px-6 py-3 text-[10px] text-muted"><span><Zap size={12} className="mr-1 inline text-[#d39a32]" />基础能量 +10</span><span><Sparkles size={12} className="mr-1 inline text-coral" />奖励能量 +3（满足其一）</span><span className="ml-auto"><Kbd>5</Kbd> 张复习 <span className="mx-1">或</span> <Kbd>2</Kbd> 个 AB 片段</span></div>
      </section>

      <div className="mt-6 flex items-end justify-between"><div><div className="eyebrow">Five species</div><h2 className="display mt-1 text-[22px] font-semibold">{growing ? "下一棵树的候选伙伴" : "选择一棵树苗"}</h2></div><span className="text-[10px] text-muted">能量与时长要求不影响基础奖励，每档都能长成</span></div>
      <div className="mt-3 grid grid-cols-5 gap-3">
        {species.map((item) => { const active = growing?.species_id === item.id; const style = speciesStyle[item.id]; return <button key={item.id} disabled={!!growing || !!session || busy} onClick={() => void plant(item.id)} className={`group relative overflow-hidden rounded-[22px] border bg-panel p-3 text-left transition ${active ? "border-forest shadow-card" : "border-line hover:-translate-y-1 hover:shadow-card disabled:hover:translate-y-0"} disabled:cursor-default`}><div className="relative h-[126px] overflow-hidden rounded-[16px]" style={{ background: `linear-gradient(155deg, ${style.accent}, ${style.from})` }}><div className="absolute inset-0 opacity-25 paper-grain" /><TreeArt speciesId={item.id} growth={active ? .42 + energyPercent / 100 * .58 : .72} className="absolute inset-0 h-full w-full transition duration-500 group-hover:scale-105" />{active && <span className="absolute left-2 top-2 rounded-full bg-forest px-2 py-1 text-[8px] font-bold uppercase tracking-wider text-white">当前 · Growing</span>}{!growing && <span className="absolute inset-0 grid place-items-center bg-[#173d2a]/0 opacity-0 transition group-hover:bg-[#173d2a]/20 group-hover:opacity-100"><span className="rounded-full bg-panel px-3 py-1.5 text-[10px] font-bold text-forest shadow"><Sprout size={11} className="mr-1 inline" />种下它</span></span>}</div><div className="mt-3 flex items-start justify-between"><div><div className="text-[13px] font-bold">{item.name_zh}</div><div className="text-[9px] uppercase tracking-wider text-muted">{item.name_en}</div></div><span className="chip !px-2 !py-0.5 !text-[9px]">{item.title_badge}</span></div><div className="mt-2 flex items-center justify-between text-[10px] text-muted"><span><Zap size={10} className="mr-0.5 inline text-[#d39a32]" />{item.energy_required.toLocaleString()} 能量</span><span>约 {Math.ceil(item.energy_required / 10)} 次专注</span></div></button>; })}
      </div>

      <div className="mt-7 flex items-end justify-between"><div><div className="eyebrow">Memory grove</div><h2 className="display mt-1 text-[22px] font-semibold">已长成的森林</h2></div><span className="text-[10px] text-muted">每一棵树都记得你专注过的时刻</span></div>
      {overview?.history.length ? <div className="mt-3 grid grid-cols-4 gap-3">{overview.history.map((tree) => { const style = speciesStyle[tree.species_id]; return <div key={tree.id} className="relative overflow-hidden rounded-[22px] border border-line bg-panel p-3"><div className="relative h-[130px] overflow-hidden rounded-[17px]" style={{ background: `linear-gradient(155deg, ${style.accent}, ${style.from})` }}><div className="absolute inset-0 opacity-25 paper-grain" /><TreeArt speciesId={tree.species_id} growth={1.04} className="absolute inset-0 h-full w-full" /><span className="absolute right-2 top-2 rounded-full bg-white/70 px-2 py-1 text-[8px] font-bold text-forest-deep backdrop-blur"><CheckCircle2 size={10} className="mr-1 inline" />Mature</span></div><div className="mt-3 flex items-center justify-between"><div><div className="text-xs font-bold">{tree.name_zh}</div><div className="mt-0.5 text-[9px] text-muted">{tree.matured_at ? formatDate(tree.matured_at, { year: "numeric", month: "short", day: "numeric" }) : "已长成"} · {tree.pomodoro_count} 次专注</div></div><Award size={16} style={{ color: style.to }} /></div><div className="mt-2 text-[9px] font-semibold" style={{ color: style.to }}>{tree.title_badge}</div></div>; })}</div> : <div className="mt-3"><EmptyState icon={<Leaf size={26} />} title="第一片森林还在等待" description="完成一次专注结算，第一棵小树就会在这里留下它的年轮。" /></div>}
    </div>
  );
}

import { BookOpen, Brain, CalendarDays, Clock3, FileText, Flag, Headphones, KeyRound, Leaf, ListChecks, LockKeyhole, Quote, Repeat2, ShieldCheck, Sparkles, Sprout, Timer, Trees, Volume2 } from "lucide-react";
import type { DashboardOverview, ViewName } from "../types";
import { TreeArt } from "./TreeArt";
import { ProgressBar } from "./Ui";

const tips: Record<ViewName, { kicker: string; title: string; items: { icon: typeof Brain; title: string; text: string }[] }> = {
  home: { kicker: "Today's rhythm", title: "今天的小节奏", items: [{ icon: Brain, title: "先唤醒记忆", text: "用 3–5 分钟完成到期复习，再开始新输入。" }, { icon: Headphones, title: "再听一小段", text: "一遍盲听抓大意，第二遍看字幕找声音。" }, { icon: Leaf, title: "最后留下一句", text: "只收藏今天真的想用的表达，少而常复习。" }] },
  courses: { kicker: "Import notes", title: "让素材有序生长", items: [{ icon: ListChecks, title: "Series → Level → Lesson", text: "文件夹中以 Level 1 / L2 等命名会自动识别为分级。" }, { icon: FileText, title: "正文自动提取", text: "SRT、VTT、DOCX、PDF 与 TXT 会进入全文检索。" }, { icon: LockKeyhole, title: "复制到私人书库", text: "导入后素材由应用托管，原文件夹移动也不影响播放。" }] },
  lesson: { kicker: "Shadowing method", title: "把声音留在嘴里", items: [{ icon: Flag, title: "A 设起点 · B 设终点", text: "在听懂的地方停下，用足够短的片段练习。" }, { icon: Repeat2, title: "R 循环重播", text: "先模仿节奏和连读，再尝试与录音同时开口。" }, { icon: Sparkles, title: "划词生成词卡", text: "只选真正卡住你的词或短语，把原句一并留下。" }] },
  review: { kicker: "SM-2 field guide", title: "怎样诚实评分", items: [{ icon: Clock3, title: "0–2 · 重新扎根", text: "间隔重置为 1 天，难度系数下降，并在日志中记录一次遗忘。" }, { icon: Sprout, title: "3–5 · 稳步抽枝", text: "首次通过 1 天，第二次 6 天，之后按难度系数增长。" }, { icon: Brain, title: "主动回想优先", text: "先说出答案再看背面；熟悉感不等于真的记得。" }] },
  library: { kicker: "Lexicon care", title: "让词库保持轻盈", items: [{ icon: BookOpen, title: "语境比释义更重要", text: "每次收录都保留原句，复习时能想起它出现的声音。" }, { icon: Sparkles, title: "同义表达放一起", text: "使用关联词与搭配建立语义网络，而不是背孤岛。" }, { icon: Brain, title: "到期再回来", text: "词库按下一次到期时间排序，不必一次背完所有卡片。" }] },
  forest: { kicker: "Energy rules", title: "专注结算说明", items: [{ icon: Timer, title: "基础 +10", text: "完整结束一段专注计时，当前树苗获得 10 点能量。" }, { icon: Sparkles, title: "奖励 +3", text: "计时窗口内复习至少 5 张词卡，或保存至少 2 个 AB 片段。" }, { icon: Trees, title: "五档成长", text: "樱花 100、白桦 500、银杏 1,500、橡树 4,000、红杉 10,000。" }] },
  settings: { kicker: "Privacy checklist", title: "守住你的数据", items: [{ icon: KeyRound, title: "密钥只进钥匙串", text: "API Key 与 MCP Token 不写入 SQLite、快照或日志。" }, { icon: ShieldCheck, title: "MCP 只监听回环", text: "HTTP 固定绑定 127.0.0.1，并校验 Bearer Token。" }, { icon: Clock3, title: "备份可独立恢复", text: "先校验 quick_check 与外键，再原子替换全部业务表。" }] },
};

export function RightRail({ view, overview, onNavigate }: { view: ViewName; overview: DashboardOverview | null; onNavigate: (view: ViewName) => void }) {
  const info = tips[view];
  const stats = overview?.review;
  const tree = overview?.growing_tree;
  const due = stats?.due_count ?? 0;
  const total = stats?.total_cards ?? 0;
  const mastered = stats?.mastered_cards ?? 0;
  const percent = total > 0 ? Math.round(mastered / total * 100) : 0;
  return (
    <aside className="relative hidden h-full w-[310px] shrink-0 overflow-y-auto border-l border-line bg-panel/45 px-5 pb-6 pt-5 xl:block">
      <div className="mb-5 rounded-[24px] border border-line bg-panel p-5 shadow-card">
        <div className="flex items-center justify-between"><div><div className="eyebrow">{info.kicker}</div><h3 className="display mt-1 text-lg font-semibold">{info.title}</h3></div><span className="grid h-9 w-9 place-items-center rounded-2xl bg-forest-soft text-forest"><Leaf size={17} /></span></div>
        <div className="mt-4 space-y-3.5">{info.items.map((item) => { const Icon = item.icon; return <div key={item.title} className="flex gap-3"><span className="mt-0.5 grid h-7 w-7 shrink-0 place-items-center rounded-xl bg-bg text-forest"><Icon size={14} /></span><div><div className="text-[11px] font-bold text-ink">{item.title}</div><p className="mt-0.5 text-[10px] leading-[1.65] text-muted">{item.text}</p></div></div>; })}</div>
      </div>

      {stats && (
        <div className="mb-5 rounded-[24px] border border-line bg-panel p-5">
          <div className="flex items-center justify-between"><div><div className="eyebrow">Memory pulse</div><h3 className="display mt-1 text-lg font-semibold">记忆脉搏</h3></div><div className="relative grid h-[62px] w-[62px] place-items-center rounded-full" style={{ background: "conic-gradient(var(--forest) " + percent + "%, var(--panel-2) 0)" }}><div className="grid h-[50px] w-[50px] place-items-center rounded-full bg-panel font-mono text-[12px] font-bold text-forest">{percent}%</div></div></div>
          <div className="mt-4 grid grid-cols-2 gap-2"><div className="rounded-2xl bg-bg/70 p-3"><div className="display text-[22px] font-semibold text-coral">{due}</div><div className="mt-0.5 text-[10px] text-muted">当前到期</div></div><div className="rounded-2xl bg-bg/70 p-3"><div className="display text-[22px] font-semibold text-forest">{stats.reviewed_today}</div><div className="mt-0.5 text-[10px] text-muted">今日已复习</div></div></div>
          <div className="mt-4"><div className="mb-1.5 flex justify-between text-[9px] text-muted"><span>已掌握 {mastered} 张</span><span>词库共 {total} 张</span></div><ProgressBar value={percent} /></div>
          <button onClick={() => onNavigate("review")} className="mt-4 flex w-full items-center justify-between rounded-2xl bg-forest-soft px-3.5 py-2.5 text-[11px] font-bold text-forest transition hover:bg-forest hover:text-white"><span className="flex items-center gap-2"><Brain size={14} />{due > 0 ? "复习到期词卡" : "查看记忆库"}</span><span>→</span></button>
        </div>
      )}

      {view === "home" && tree && (
        <div className="mb-5 overflow-hidden rounded-[24px] border border-line bg-panel">
          <div className="relative h-[190px] overflow-hidden" style={{ background: "linear-gradient(155deg, #e7f0e9, #d4e7d8)" }}><div className="absolute inset-0 opacity-25 paper-grain" /><TreeArt speciesId={tree.species_id} growth={.42 + Math.min(1, tree.energy_current / tree.energy_required) * .58} className="absolute inset-0 h-full w-full animate-sway" /><span className="absolute left-3 top-3 rounded-full bg-white/75 px-2.5 py-1 text-[9px] font-bold text-forest-deep backdrop-blur">正在生长</span></div>
          <div className="p-4"><div className="flex items-center justify-between"><div><div className="text-xs font-bold">{tree.name_zh}</div><div className="mt-0.5 text-[10px] text-muted">{tree.title_badge} · {tree.pomodoro_count} 次专注</div></div><button onClick={() => onNavigate("forest")} className="text-[10px] font-bold text-forest">去森林 →</button></div><ProgressBar className="mt-3" value={tree.energy_current / tree.energy_required * 100} /></div>
        </div>
      )}

      <div className="relative overflow-hidden rounded-[24px] bg-[#173d2a] p-5 text-[#f4f0e4]">
        <div className="pointer-events-none absolute -right-10 -top-12 h-36 w-36 rounded-full border border-white/10" /><Quote size={22} className="text-[#e99a84]" />
        <p className="display mt-3 text-[17px] leading-[1.55]">“A different language is a different vision of life.”</p>
        <div className="mt-3 text-[9px] font-semibold uppercase tracking-[.19em] text-[#a9c2b2]">Federico Fellini</div>
        <div className="mt-4 border-t border-white/10 pt-3 text-[10px] leading-relaxed text-[#b8ccbe]">每天十分钟真实声音，比周末突击三小时更接近流利。</div>
      </div>
      <div className="mt-4 flex items-center justify-center gap-2 text-[9px] uppercase tracking-[.17em] text-muted"><CalendarDays size={11} /> Grow slowly · remember deeply</div>
    </aside>
  );
}

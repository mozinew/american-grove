import { ArrowRight, BookOpen, Brain, CalendarDays, CheckCircle2, Clock3, Flame, Leaf, Play, Sparkles, Timer, Trees } from "lucide-react";
import type { DashboardOverview, ViewName } from "../types";
import { greeting } from "../lib/api";
import { TreeArt } from "../components/TreeArt";
import { ProgressBar } from "../components/Ui";

interface Props { overview: DashboardOverview; onNavigate: (view: ViewName) => void; onOpenLesson: (id: number) => void }

export function HomeView({ overview, onNavigate, onOpenLesson }: Props) {
  const stats = overview.review;
  const progress = stats.total_cards > 0 ? Math.round(stats.mastered_cards / stats.total_cards * 100) : 0;
  const tree = overview.growing_tree;
  const treeProgress = tree ? Math.min(100, Math.round(tree.energy_current / tree.energy_required * 100)) : 100;
  const date = new Intl.DateTimeFormat("zh-CN", { month: "long", day: "numeric", weekday: "long" }).format(new Date());
  return (
    <div className="page-enter">
      <div className="mb-7 flex items-end justify-between">
        <div>
          <div className="eyebrow mb-2"><CalendarDays size={12} className="mr-1 inline" /> {date}</div>
          <h1 className="display text-[34px] font-semibold leading-tight tracking-[-.03em]">{greeting()}，欢迎回到林间。</h1>
          <p className="mt-2 text-[13px] text-muted">听见真实的美语，把每一次复习都变成一点生长。</p>
        </div>
        <div className="hidden items-center gap-2 rounded-full border border-line bg-panel px-3 py-1.5 text-[11px] font-medium text-muted xl:flex"><span className="h-1.5 w-1.5 rounded-full bg-coral" /> {stats.reviewed_today > 0 ? `今天已留下 ${stats.reviewed_today} 次回忆` : "今天还没有复习记录"}</div>
      </div>

      <section className="relative overflow-hidden rounded-[30px] bg-[#173d2a] p-8 text-[#f6f2e7] shadow-soft">
        <div className="pointer-events-none absolute inset-0 opacity-25 paper-grain" />
        <div className="pointer-events-none absolute -right-12 -top-32 h-[360px] w-[360px] rounded-full border border-white/15" />
        <div className="pointer-events-none absolute -right-2 -top-20 h-[280px] w-[280px] rounded-full border border-white/10" />
        <div className="pointer-events-none absolute right-20 top-8 opacity-30"><Leaf size={92} strokeWidth={.8} /></div>
        <div className="relative z-10 max-w-[610px]">
          <div className="mb-4 inline-flex items-center gap-2 rounded-full border border-white/15 bg-white/[.07] px-3 py-1 text-[10px] font-semibold uppercase tracking-[.17em] text-[#c6d9cb]"><Sparkles size={12} /> Your daily grove</div>
          <h2 className="display text-[36px] font-medium leading-[1.15] tracking-[-.025em]">
            {stats.due_count > 0 ? <>让今天到期的 <span className="text-[#f2a48f]">{stats.due_count}</span> 张记忆<br />重新长出声音。</> : <>今天的记忆已经<br />安静地扎根了。</>}
          </h2>
          <p className="mt-4 max-w-lg text-[13px] leading-relaxed text-[#b7cbbd]">
            {stats.due_count > 0 ? "间隔重复会在关键时刻把你带回词句身边。先复习一小轮，再去听一段喜欢的课。" : "可以继续一节课程，或者种下一棵专注树。新的到期词卡会在合适的时候回来。"}
          </p>
          <div className="mt-7 flex flex-wrap items-center gap-3">
            <button onClick={() => onNavigate("review")} className="inline-flex items-center gap-2 rounded-full bg-[#f7f2e6] px-5 py-3 text-[13px] font-bold text-[#173d2a] transition hover:-translate-y-0.5 hover:shadow-xl">
              <Brain size={16} /> {stats.due_count > 0 ? "开始今日复习" : "查看记忆库"} <ArrowRight size={15} />
            </button>
            {overview.continue_lesson && <button onClick={() => onOpenLesson(overview.continue_lesson!.lesson_id)} className="inline-flex items-center gap-2 rounded-full border border-white/20 px-5 py-3 text-[13px] font-semibold text-white/90 transition hover:bg-white/10"><Play size={15} fill="currentColor" /> 继续上一课</button>}
          </div>
        </div>
        <div className="absolute bottom-7 right-8 hidden text-right lg:block">
          <div className="display text-[64px] font-medium leading-none text-white/95">{String(stats.due_count).padStart(2, "0")}</div>
          <div className="mt-1 text-[10px] font-semibold uppercase tracking-[.22em] text-[#a9c2b2]">cards waiting</div>
        </div>
      </section>

      <div className="mt-5 grid grid-cols-2 gap-5">
        <section className="card group relative overflow-hidden p-6">
          <div className="mb-5 flex items-center justify-between"><span className="grid h-10 w-10 place-items-center rounded-2xl bg-coral-soft text-coral"><BookOpen size={19} /></span><span className="chip">{overview.completed_lessons}/{overview.total_lessons} 已完成</span></div>
          <div className="eyebrow">Continue listening</div>
          {overview.continue_lesson ? (
            <>
              <h3 className="display mt-1.5 text-[22px] font-semibold leading-tight">{overview.continue_lesson.lesson_title}</h3>
              <p className="mt-1.5 text-xs text-muted">{overview.continue_lesson.series_title} · {overview.continue_lesson.level_title}</p>
              <div className="mt-6 flex items-center justify-between">
                <button onClick={() => onOpenLesson(overview.continue_lesson!.lesson_id)} className="btn-primary !py-2"><Play size={14} fill="currentColor" /> 继续学习</button>
                <button onClick={() => onNavigate("courses")} className="btn-ghost">全部课程 <ArrowRight size={14} /></button>
              </div>
            </>
          ) : <><h3 className="display mt-2 text-xl font-semibold">导入你的第一门课程</h3><p className="mt-2 text-xs leading-relaxed text-muted">支持本地文件夹或 ZIP，兼容 Little Fox 的分级素材结构。</p><button onClick={() => onNavigate("courses")} className="btn-primary mt-6 !py-2">前往课程库</button></>}
        </section>

        <section className="card group relative overflow-hidden p-6">
          <div className="absolute -right-8 -top-10 h-48 w-48 rounded-full bg-forest-soft/70" />
          <div className="relative flex items-start justify-between">
            <div>
              <div className="mb-5 grid h-10 w-10 place-items-center rounded-2xl bg-forest-soft text-forest"><Trees size={19} /></div>
              <div className="eyebrow">Focus forest</div>
              {tree ? <><h3 className="display mt-1.5 text-[22px] font-semibold">{tree.name_zh} <span className="ml-1 text-sm font-normal text-muted">{tree.title_badge}</span></h3><p className="mt-1.5 text-xs text-muted">还差 {Math.max(0, tree.energy_required - tree.energy_current)} 能量长成 · {tree.pomodoro_count} 次专注</p></> : <><h3 className="display mt-1.5 text-[22px] font-semibold">林间有一块空地</h3><p className="mt-1.5 text-xs text-muted">选一棵喜欢的树，开始新的专注。</p></>}
            </div>
            <div className="relative z-10 -mr-3 -mt-2 h-[132px] w-[132px]"><TreeArt speciesId={tree?.species_id ?? "sakura"} growth={tree ? .45 + treeProgress / 100 * .55 : .5} className="h-full w-full animate-sway" /></div>
          </div>
          <div className="relative mt-2"><ProgressBar value={treeProgress} /><div className="mt-3 flex items-center justify-between"><span className="text-[11px] font-medium text-muted">{tree ? `${tree.energy_current} / ${tree.energy_required} 能量` : "等待播种"}</span><button onClick={() => onNavigate("forest")} className="inline-flex items-center gap-1 text-xs font-bold text-forest hover:underline">{overview.active_session ? "继续专注" : "进入森林"} <ArrowRight size={13} /></button></div></div>
        </section>
      </div>

      <div className="mt-5 grid grid-cols-4 gap-3">
        {[
          { label: "词卡总数", value: stats.total_cards, note: `已掌握 ${stats.mastered_cards}`, icon: Brain, tone: "text-forest bg-forest-soft" },
          { label: "连续积累", value: stats.total_reviews, note: "累计复习次数", icon: Flame, tone: "text-coral bg-coral-soft" },
          { label: "今日回忆", value: stats.reviewed_today, note: "每一次都算数", icon: CheckCircle2, tone: "text-[#a67422] bg-[#f9efd6]" },
          { label: "课程进度", value: overview.total_lessons ? `${Math.round(overview.completed_lessons / overview.total_lessons * 100)}%` : "—", note: `收获 ${overview.history_trees} 棵大树`, icon: Timer, tone: "text-[#506a85] bg-[#e9eff5]" },
        ].map((item) => { const Icon = item.icon; return <div key={item.label} className="card-flat p-4"><div className={`mb-3 grid h-8 w-8 place-items-center rounded-xl ${item.tone}`}><Icon size={15} /></div><div className="display text-[24px] font-semibold leading-none">{item.value}</div><div className="mt-2 text-xs font-semibold">{item.label}</div><div className="mt-0.5 text-[10px] text-muted">{item.note}</div></div>; })}
      </div>
      <div className="mt-4 flex items-center gap-2 px-1 text-[11px] text-muted"><Clock3 size={13} /> 到期间隔与森林能量都保存在本机 SQLite，离线也会安静地陪你学习。</div>
    </div>
  );
}

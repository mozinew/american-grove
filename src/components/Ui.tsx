import type { ReactNode } from "react";
import { BookOpen, Brain, Clock3, Home, Library, Settings, Sprout, Trees } from "lucide-react";
import type { ViewName } from "../types";

export interface ToastData { id: number; message: string; tone: "success" | "error" | "info" }

export function BrandMark({ size = 34 }: { size?: number }) {
  return (
    <div className="relative grid shrink-0 place-items-center rounded-[11px] bg-[#f7f4ea] text-forest-deep shadow-sm" style={{ width: size, height: size }}>
      <BookOpen size={size * 0.5} strokeWidth={2.2} />
      <span className="absolute -right-0.5 -top-0.5 h-2.5 w-2.5 rounded-full border-2 border-forest-deep bg-coral" />
    </div>
  );
}

const navItems: { id: ViewName; label: string; hint: string; icon: typeof Home }[] = [
  { id: "home", label: "今日林间", hint: "Today", icon: Home },
  { id: "courses", label: "分级课程", hint: "Courses", icon: BookOpen },
  { id: "review", label: "记忆复习", hint: "Review", icon: Brain },
  { id: "library", label: "我的词库", hint: "Lexicon", icon: Library },
  { id: "forest", label: "专注森林", hint: "Forest", icon: Trees },
];

export function Sidebar({ view, onNavigate, dueCount }: { view: ViewName; onNavigate: (view: ViewName) => void; dueCount: number }) {
  return (
    <aside className="relative flex h-full w-[228px] shrink-0 flex-col overflow-hidden text-[var(--sidebar-ink)]" style={{ background: "linear-gradient(165deg, var(--sidebar) 0%, var(--sidebar-2) 100%)", overflow: "clip" }}>
      <div className="pointer-events-none absolute inset-0 opacity-[.12]" style={{ backgroundImage: "radial-gradient(#fff .7px, transparent .7px)", backgroundSize: "14px 14px" }} />
      <div className="pointer-events-none absolute -bottom-24 -left-28 h-72 w-72 rounded-full border border-white/10" />
      <div className="pointer-events-none absolute -bottom-12 -left-16 h-48 w-48 rounded-full border border-white/10" />
      <div className="drag-region relative h-[52px] shrink-0" />
      <div className="relative flex items-center gap-3 px-5 pb-7 pt-1">
        <BrandMark size={38} />
        <div>
          <div className="display text-[20px] font-semibold leading-none tracking-[-.02em]">American Grove</div>
          <div className="mt-1.5 text-[9px] font-semibold uppercase tracking-[.24em] text-[var(--sidebar-muted)]">Grow your English</div>
        </div>
      </div>
      <div className="relative px-3">
        <div className="mb-2 px-3 text-[9px] font-bold uppercase tracking-[.22em] text-[var(--sidebar-muted)]">学习空间</div>
        <nav className="space-y-1">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = view === item.id || (item.id === "courses" && view === "lesson");
            return (
              <button key={item.id} onClick={() => onNavigate(item.id)} className={`group flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition-all duration-200 ${active ? "bg-white/[.13] text-white shadow-[inset_0_0_0_1px_rgba(255,255,255,.08)]" : "text-[var(--sidebar-muted)] hover:bg-white/[.07] hover:text-white"}`}>
                <span className={`grid h-8 w-8 place-items-center rounded-xl transition ${active ? "bg-[#f7f4ea] text-forest-deep" : "bg-white/[.06] group-hover:bg-white/[.1]"}`}><Icon size={16} strokeWidth={2} /></span>
                <span className="min-w-0 flex-1">
                  <span className="block text-[13px] font-semibold">{item.label}</span>
                  <span className={`block text-[9px] uppercase tracking-[.14em] ${active ? "text-white/55" : "text-[var(--sidebar-muted)]/65"}`}>{item.hint}</span>
                </span>
                {item.id === "review" && dueCount > 0 && <span className="grid h-5 min-w-5 place-items-center rounded-full bg-coral px-1.5 text-[10px] font-bold text-white">{dueCount > 99 ? "99+" : dueCount}</span>}
              </button>
            );
          })}
        </nav>
      </div>
      <div className="relative mt-auto p-3">
        <div className="mb-3 rounded-[20px] border border-white/10 bg-white/[.055] p-3.5 backdrop-blur-sm">
          <div className="mb-2 flex items-center gap-2 text-[11px] font-semibold text-white/85"><Sprout size={14} className="text-[#9ec9a4]" /> Keep growing, quietly.</div>
          <p className="text-[10px] leading-relaxed text-[var(--sidebar-muted)]">每天一点美语输入，让声音、表达与记忆长成自己的森林。</p>
        </div>
        <button onClick={() => onNavigate("settings")} className={`flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition ${view === "settings" ? "bg-white/[.13] text-white" : "text-[var(--sidebar-muted)] hover:bg-white/[.07] hover:text-white"}`}>
          <span className="grid h-8 w-8 place-items-center rounded-xl bg-white/[.06]"><Settings size={16} /></span>
          <span><span className="block text-[13px] font-semibold">设置</span><span className="block text-[9px] uppercase tracking-[.14em] opacity-60">Preferences</span></span>
        </button>
        <div className="mt-3 flex items-center justify-between px-3 text-[9px] tracking-wide text-[var(--sidebar-muted)]/60"><span>LOCAL · PRIVATE</span><span>v0.2.0</span></div>
      </div>
    </aside>
  );
}

export function PageHeader({ eyebrow, title, description, action }: { eyebrow: string; title: string; description?: string; action?: ReactNode }) {
  return (
    <div className="mb-6 flex items-end justify-between gap-4">
      <div>
        <div className="eyebrow mb-2">{eyebrow}</div>
        <h1 className="display text-[31px] font-semibold leading-tight tracking-[-.025em] text-ink">{title}</h1>
        {description && <p className="mt-2 max-w-2xl text-[13px] leading-relaxed text-muted">{description}</p>}
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}

export function Spinner({ size = 18 }: { size?: number }) {
  return <span className="inline-block animate-spin rounded-full border-2 border-current border-r-transparent align-[-2px]" style={{ width: size, height: size }} />;
}

export function EmptyState({ icon, title, description, action }: { icon: ReactNode; title: string; description: string; action?: ReactNode }) {
  return (
    <div className="card flex min-h-[300px] flex-col items-center justify-center px-8 py-12 text-center">
      <div className="mb-5 grid h-16 w-16 place-items-center rounded-[22px] bg-forest-soft text-forest">{icon}</div>
      <h3 className="display text-xl font-semibold text-ink">{title}</h3>
      <p className="mt-2 max-w-sm text-sm leading-relaxed text-muted">{description}</p>
      {action && <div className="mt-6">{action}</div>}
    </div>
  );
}

export function ProgressBar({ value, className = "", tone = "green" }: { value: number; className?: string; tone?: "green" | "coral" | "gold" }) {
  const background = tone === "coral" ? "var(--coral)" : tone === "gold" ? "#d5a23d" : "var(--forest)";
  return <div className={`h-1.5 overflow-hidden rounded-full bg-panel-2 ${className}`}><div className="h-full rounded-full transition-all duration-700" style={{ width: `${Math.max(0, Math.min(100, value))}%`, background }} /></div>;
}

export function ClockText({ seconds, label }: { seconds: number; label?: string }) {
  return <span className="inline-flex items-center gap-1.5 tabular-nums"><Clock3 size={13} />{label && <span>{label}</span>}{Math.floor(seconds / 60)}:{String(Math.floor(seconds % 60)).padStart(2, "0")}</span>;
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="inline-flex h-6 min-w-6 items-center justify-center rounded-lg border border-line-strong bg-panel px-1.5 font-mono text-[10px] font-semibold text-ink shadow-[0_1px_0_var(--line-strong)]">{children}</kbd>;
}

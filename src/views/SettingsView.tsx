import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Bot, Check, Copy, Database, Download, Eye, EyeOff, KeyRound, LockKeyhole, Monitor, Moon, Server, ShieldCheck, Sparkles, Sun, Upload } from "lucide-react";
import { api, isTauri, toApiError } from "../lib/api";
import type { SettingsOverview } from "../types";
import { PageHeader, Spinner, type ToastData } from "../components/Ui";

interface Props { notify: (message: string, tone?: ToastData["tone"]) => void; onDataChanged: () => Promise<void>; theme: "auto" | "light" | "dark"; onThemeChange: (theme: "auto" | "light" | "dark") => void }

export function SettingsView({ notify, onDataChanged, theme, onThemeChange }: Props) {
  const [settings, setSettings] = useState<SettingsOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [baseUrl, setBaseUrl] = useState("https://api.openai.com/v1");
  const [model, setModel] = useState("gpt-4o-mini");
  const [apiKey, setApiKey] = useState("");
  const [savingLlm, setSavingLlm] = useState(false);
  const [showToken, setShowToken] = useState(false);
  const [backupBusy, setBackupBusy] = useState<"export" | "restore" | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    void (async () => {
      try {
        const next = await api.settings();
        setSettings(next); setBaseUrl(next.llm.base_url); setModel(next.llm.model);
      } catch (error) { notify(toApiError(error).message, "error"); }
      finally { setLoading(false); }
    })();
  }, [notify]);

  async function saveLlm() {
    setSavingLlm(true);
    try {
      const updated = await api.saveLlm(baseUrl.trim(), model.trim(), apiKey.trim() || undefined, false);
      setSettings((previous) => previous ? { ...previous, llm: updated } : previous);
      setApiKey("");
      await onDataChanged();
      notify("AI 教练配置已保存，API Key 只写入 macOS 钥匙串。", "success");
    } catch (error) { notify(toApiError(error).message, "error"); }
    finally { setSavingLlm(false); }
  }

  async function clearKey() {
    setSavingLlm(true);
    try {
      const updated = await api.saveLlm(baseUrl.trim(), model.trim(), undefined, true);
      setSettings((previous) => previous ? { ...previous, llm: updated } : previous);
      setApiKey("");
      await onDataChanged();
      notify("已从 macOS 钥匙串移除 API Key。", "info");
    } catch (error) { notify(toApiError(error).message, "error"); }
    finally { setSavingLlm(false); }
  }

  async function copyToken() {
    if (!settings) return;
    try {
      await navigator.clipboard.writeText(settings.mcp.bearer_token);
      setCopied(true); window.setTimeout(() => setCopied(false), 1800);
      notify("MCP Bearer Token 已复制到剪贴板。", "success");
    } catch { notify("复制失败，请展开 Token 后手动选择复制。", "info"); }
  }

  async function exportBackup() {
    if (!isTauri()) return;
    try {
      const path = await save({ title: "导出 American Grove 快照", defaultPath: "american-grove-" + new Date().toISOString().slice(0, 10) + ".sqlite3", filters: [{ name: "SQLite 快照", extensions: ["sqlite3"] }] });
      if (!path) return;
      setBackupBusy("export");
      const info = await api.exportBackup(path);
      notify("已导出一致性快照（" + Math.max(1, Math.round(info.size_bytes / 1024)) + " KB）。", "success");
    } catch (error) { notify(toApiError(error).message, "error"); }
    finally { setBackupBusy(null); }
  }

  async function restoreBackup() {
    if (!isTauri()) return;
    try {
      const path = await open({ title: "选择 SQLite 快照恢复", multiple: false, filters: [{ name: "SQLite 快照", extensions: ["sqlite3", "db", "sqlite"] }] });
      if (!path || Array.isArray(path)) return;
      setBackupBusy("restore");
      const info = await api.restoreBackup(path);
      await onDataChanged();
      notify("已从快照恢复 " + info.tables_restored + " 张表，外键与全文索引校验通过。", "success");
    } catch (error) { notify(toApiError(error).message, "error"); }
    finally { setBackupBusy(null); }
  }

  if (loading || !settings) return <div className="grid h-[70vh] place-items-center text-muted"><Spinner size={24} /></div>;
  return (
    <div className="page-enter">
      <PageHeader eyebrow="Local-first preferences" title="设置" description="配置 AI 美语教练与本地 Agent 接入。API Key 和 MCP Token 都保存在 macOS 钥匙串；数据库只记录非敏感配置。" action={<span className="chip-green"><ShieldCheck size={13} /> 本地优先 · 私密存储</span>} />
      <div className="grid grid-cols-[1.08fr_.92fr] gap-5">
        <div className="space-y-5">
          <section className="card p-6">
            <div className="mb-5 flex items-start justify-between">
              <div className="flex items-center gap-3"><span className="grid h-11 w-11 place-items-center rounded-2xl bg-coral-soft text-coral"><Bot size={21} /></span><div><h2 className="display text-xl font-semibold">AI 美语教练</h2><p className="mt-0.5 text-[11px] text-muted">调用任何兼容 OpenAI Chat Completions 的模型</p></div></div>
              <span className={settings.llm.has_api_key ? "chip-green" : "chip-coral"}>{settings.llm.has_api_key ? <Check size={11} /> : <KeyRound size={11} />}{settings.llm.has_api_key ? "密钥就绪 · " + settings.llm.key_source : "尚未配置密钥"}</span>
            </div>
            <div className="grid grid-cols-[1.25fr_.75fr] gap-3">
              <div><label className="setting-label">API Base URL</label><input className="input font-mono !text-xs" value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} placeholder="https://api.openai.com/v1" /></div>
              <div><label className="setting-label">模型名称</label><input className="input font-mono !text-xs" value={model} onChange={(event) => setModel(event.target.value)} placeholder="gpt-4o-mini" /></div>
            </div>
            <label className="setting-label mt-4">API Key <span className="font-normal text-muted">· {settings.llm.has_api_key ? "已保存在 macOS 钥匙串，留空保持现有值" : "输入后将加密保存到 macOS 钥匙串"}</span></label>
            <div className="flex gap-2">
              <div className="relative flex-1"><LockKeyhole size={14} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-muted" /><input type="password" autoComplete="off" className="input !pl-10 font-mono !text-xs" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={settings.llm.has_api_key ? "••••••••••••••••  留空表示不修改" : "sk-..."} /></div>
              <button onClick={() => void saveLlm()} disabled={savingLlm || !baseUrl.trim() || !model.trim()} className="btn-primary">{savingLlm ? <Spinner size={14} /> : <Check size={15} />} 保存</button>
            </div>
            <div className="mt-4 flex items-start gap-2 rounded-2xl bg-forest-soft/60 p-3.5 text-[11px] leading-relaxed text-muted"><ShieldCheck size={15} className="mt-0.5 shrink-0 text-forest" /><span>密钥通过 macOS 系统 Keychain 保存，不进入 SQLite、备份文件或日志。模型返回必须通过严格 JSON Schema；代码围栏、字段缺失或非法枚举都会以 <code className="font-mono text-[10px] text-coral">ERR_AI_SCHEMA</code> 拒绝，词库不会写入脏数据。</span></div>
            {settings.llm.has_api_key && <button onClick={() => void clearKey()} disabled={savingLlm} className="mt-3 text-[11px] font-semibold text-coral hover:underline">移除已保存的 API Key</button>}
          </section>

          <section className="card p-6">
            <div className="mb-5 flex items-start justify-between">
              <div className="flex items-center gap-3"><span className="grid h-11 w-11 place-items-center rounded-2xl bg-[#e9eff5] text-[#506a85]"><Server size={21} /></span><div><h2 className="display text-xl font-semibold">Agent / MCP 接入</h2><p className="mt-0.5 text-[11px] text-muted">外部 Agent 可通过本机 HTTP 或独立 stdio 进程读写学习数据</p></div></div>
              <span className={settings.mcp.running ? "chip-green" : "chip-coral"}><span className={"h-1.5 w-1.5 rounded-full " + (settings.mcp.running ? "bg-forest" : "bg-coral")} />{settings.mcp.running ? "HTTP 服务运行中" : "HTTP 未启动"}</span>
            </div>
            <div className="rounded-[20px] border border-line bg-bg/55 p-4"><div className="flex items-center justify-between"><span className="eyebrow">Streamable local endpoint</span><span className="chip">仅回环 · 127.0.0.1</span></div><div className="mt-2 font-mono text-[12px] font-semibold text-forest">{settings.mcp.url}</div><p className="mt-1 text-[10px] text-muted">{settings.mcp.status_message}</p></div>
            <label className="setting-label mt-4">Bearer Token <span className="font-normal text-muted">· 保存在钥匙串</span></label>
            <div className="flex items-center gap-2">
              <div className="flex min-w-0 flex-1 items-center gap-2 rounded-2xl border border-line bg-bg px-3.5 py-2.5"><KeyRound size={14} className="shrink-0 text-muted" /><code className="min-w-0 flex-1 truncate font-mono text-[10px] text-ink">{showToken ? settings.mcp.bearer_token : "•".repeat(36)}</code><button className="text-muted hover:text-ink" onClick={() => setShowToken((value) => !value)}>{showToken ? <EyeOff size={15} /> : <Eye size={15} />}</button></div>
              <button className="btn-secondary !px-3.5" onClick={() => void copyToken()}>{copied ? <Check size={15} /> : <Copy size={15} />}{copied ? "已复制" : "复制"}</button>
            </div>
            <div className="mt-4 grid grid-cols-3 gap-2">
              {[["01", "鉴权", "Authorization: Bearer <token>"], ["02", "初始化", "POST /mcp · initialize"], ["03", "调用工具", "tools/list · tools/call"]].map(([number, label, detail], index) => <div key={number} className={"rounded-2xl border p-3 " + (index === 0 ? "border-forest/25 bg-forest-soft/45" : "border-line bg-panel")}><div className="font-mono text-[9px] font-bold text-coral">{number}</div><div className="mt-1 text-[11px] font-semibold">{label}</div><div className="mt-1 break-words text-[9px] leading-relaxed text-muted">{detail}</div></div>)}
            </div>
            <p className="mt-4 text-[11px] leading-relaxed text-muted">内置 5 个工具：<b>add_vocabulary</b>、<b>get_due_reviews</b>、<b>submit_review_rating</b>、<b>query_course_progress</b>、<b>get_forest_status</b>。stdio 可用应用可执行文件加 <code className="rounded bg-panel-2 px-1.5 py-0.5 font-mono text-[10px]">--mcp-stdio</code> 启动，或使用工作区构建的 <code className="rounded bg-panel-2 px-1.5 py-0.5 font-mono text-[10px]">american-grove-mcp</code>。HTTP 监听固定为本机回环地址，不向公网暴露。</p>
          </section>
        </div>

        <div className="space-y-5">
          <section className="card p-6">
            <div className="mb-4 flex items-center gap-3"><span className="grid h-11 w-11 place-items-center rounded-2xl bg-[#f9efd6] text-[#a67422]"><Sparkles size={21} /></span><div><h2 className="display text-xl font-semibold">外观</h2><p className="mt-0.5 text-[11px] text-muted">默认跟随 macOS 系统外观</p></div></div>
            <div className="grid grid-cols-3 gap-2">
              {([["auto", "跟随系统", Monitor], ["light", "浅色", Sun], ["dark", "深色", Moon]] as ["auto" | "light" | "dark", string, typeof Sun][]).map(([value, label, Icon]) => <button key={value} onClick={() => onThemeChange(value)} className={"flex flex-col items-center gap-2 rounded-[18px] border px-2 py-3 text-[11px] font-semibold transition " + (theme === value ? "border-forest bg-forest-soft text-forest" : "border-line bg-bg/50 text-muted hover:text-ink")}><Icon size={18} />{label}{theme === value && <span className="h-1 w-4 rounded-full bg-forest" />}</button>)}
            </div>
          </section>

          <section className="card p-6">
            <div className="mb-4 flex items-center gap-3"><span className="grid h-11 w-11 place-items-center rounded-2xl bg-forest-soft text-forest"><Database size={21} /></span><div><h2 className="display text-xl font-semibold">数据与备份</h2><p className="mt-0.5 text-[11px] text-muted">SQLite 一致性快照 · 原子恢复 · 外键校验</p></div></div>
            <p className="text-[11px] leading-relaxed text-muted">导出使用 <code className="font-mono text-[10px]">VACUUM INTO</code> 生成完整独立快照；恢复时先做完整性与外键检查，再在单个事务中替换全部表并重建 FTS5 索引。密钥不在备份中。</p>
            <div className="mt-4 grid grid-cols-2 gap-2"><button className="btn-primary" onClick={() => void exportBackup()} disabled={!!backupBusy}>{backupBusy === "export" ? <Spinner size={14} /> : <Download size={15} />} 导出快照</button><button className="btn-secondary" onClick={() => void restoreBackup()} disabled={!!backupBusy}>{backupBusy === "restore" ? <Spinner size={14} /> : <Upload size={15} />} 恢复快照</button></div>
            <div className="mt-4 flex items-start gap-2 rounded-2xl bg-panel-2 p-3 text-[10px] leading-relaxed text-muted"><Database size={14} className="mt-0.5 shrink-0" /><span>数据目录：<code className="break-all font-mono">~/Library/Application Support/com.americangrove.grove</code>。学习记录、词卡、课程索引与设置都在这里，离线可用。</span></div>
          </section>

          <section className="card overflow-hidden">
            <div className="bg-[#173d2a] px-6 py-5 text-[#f6f2e7]"><div className="flex items-center justify-between"><div><div className="text-[9px] font-bold uppercase tracking-[.2em] text-[#a9c4b2]">American Grove</div><h2 className="display mt-1 text-xl font-semibold">关于这座私人林间</h2></div><span className="rounded-full border border-white/15 px-2.5 py-1 font-mono text-[9px] text-[#c2d6c8]">v0.2.0</span></div></div>
            <div className="space-y-3 p-5 text-[11px] leading-relaxed text-muted">
              <div className="flex items-start gap-2"><ShieldCheck size={14} className="mt-0.5 shrink-0 text-forest" /><span>本地优先：学习数据保存在 SQLite，AI 只在你主动生成词卡时调用所配置的兼容接口。</span></div>
              <div className="flex items-start gap-2"><Monitor size={14} className="mt-0.5 shrink-0 text-forest" /><span>首期目标：macOS Universal，同时支持 Intel x86_64 与 Apple Silicon arm64。</span></div>
              <div className="divider" /><div className="flex items-center justify-between"><span>隐私 · 离线 · 可迁移</span><span className="font-mono text-[9px] tracking-wider">GROW QUIETLY</span></div>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}

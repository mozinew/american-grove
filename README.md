# American Grove

面向美国英语日常口语与听力进阶的 macOS 本地优先桌面客户端。首期同时面向 Intel 与 Apple Silicon，使用 Tauri v2、Rust、SQLite（WAL）、React 19 与 Tailwind CSS 构建。

应用把「分级音视频/文档 → AB 复读 → AI 结构化词卡 → SM-2 记忆复习 → 专注森林 → MCP 外部读写」放在同一份本地数据上。学习数据默认不离开电脑；只有主动生成词卡时才会调用你配置的兼容 LLM 接口。

版本记录见 [CHANGELOG.md](CHANGELOG.md)，当前版本说明见 [docs/releases/v0.2.0.md](docs/releases/v0.2.0.md)。

## 已实现范围

| 模块 | 实现 |
| --- | --- |
| macOS 桌面端 | Tauri v2 原生窗口、系统托盘与到期角标、点击通知直达复习页、关闭窗口后驻留托盘、浅色/深色/跟随系统 |
| 课程 | 通用 Series → Level → Lesson CRUD；手动建课/建分级；课程与分级可选封面、简介；按分级批量上传音视频、字幕、PDF、Word 与文本；导入本地文件夹与 ZIP；兼容 Little Fox 离线素材组织方式 |
| 目录同步 | 每门课程拥有应用受管镜像；导入文件夹自动建立同步关系，也可为自建课程绑定本地文件夹；手动同步 + 每门课程独立自动同步开关与间隔；外部新增/修改/删除/重命名自动融合；双方冲突保留两版并由用户选择外部或软件为准；按 Level 展示文件名，应用内重命名双向回写电脑文件夹 |
| Level 目录树 | 每个 Level 可独立关联一个本地文件夹；支持“多门课程 → Audio/Video/Words/Text…”任意深度目录；空目录与真实层级双向镜像；在选中文件夹批量上传、新建/重命名文件夹、手动/自动同步、冲突选择和文件重命名回写 |
| 素材与文本 | 音频、视频、SRT/VTT、PDF、DOCX、TXT/Markdown；导入时提取字幕、Word 与 PDF 正文；SQLite FTS5 全文检索并保留 LIKE 回退 |
| 播放器 | 音频/视频播放、字幕与文档阅读、拖动选择词句、A 设起点、B 设终点并循环、R 重播、快捷键、AB 片段持久化与循环次数记录 |
| AI 词卡 | OpenAI Chat Completions 兼容接口；可配置 Base URL、模型与 Key；严格 JSON Schema；幂等入库、例句与语境去重合并、保留 SM-2 进度；非法返回值返回 `ERR_AI_SCHEMA` 且不写库 |
| 记忆复习 | SM-2 0–5 评分、1 天 / 6 天 / EF 增长间隔、遗忘重置与 lapses、事务内写 review_logs、到期队列、正反面卡片与键盘评分 |
| 专注森林 | 默认 25 分钟番茄钟、暂停/继续、番茄会话持久化；5 档树种；基础 +10、复习 ≥5 或 AB ≥2 奖励 +3；成熟结算、溢出能量、新树苗与历史森林 |
| MCP | 内置仅回环 HTTP `127.0.0.1:39120/mcp`、Bearer Token 常量时间比较、initialize / tools/list / tools/call；独立 `american-grove-mcp` stdio 进程；应用可执行文件也支持 `--mcp-stdio`；5 个核心工具 |
| 设置与安全 | API Key 与 MCP Token 只存 macOS Keychain；SQLite 不落明文；VACUUM INTO 一致性备份；校验 quick_check/外键后在单事务内恢复并重建 FTS |

### 五个 MCP 工具

- `add_vocabulary`：调用已配置的 LLM 扩展表达，再幂等写入词库。
- `get_due_reviews`：读取到期的完整词卡。
- `submit_review_rating`：以 `mcp_agent` 模式提交评分并推进 SM-2。
- `query_course_progress`：查询系列、级别、课时与完成度。
- `get_forest_status`：查询当前树、能量、专注会话与成熟森林。

协议与教学流程说明见 [skills/american-grove-coach/SKILL.md](skills/american-grove-coach/SKILL.md)。

## 界面

应用采用三栏布局：左侧深松绿导航，中间主要工作区，右侧根据当前页面展示记忆脉搏、方法提示、能量规则与隐私清单。首次启动会为开发联调自动写入示例系列，并把内置的离线 TTS 音频、SRT、PDF 与 DOCX 复制到应用数据目录，因此断网也能体验播放、检索、复习与森林。

六个主要区域：

1. **今日林间**：到期数量、继续学习、当前树苗、今日回忆与课程进度。
2. **分级课程**：文件夹/ZIP 导入、可折叠系列与级别、全文检索结果。
3. **课程播放器**：素材切换、音频/视频、AB 阴影跟读、可划词正文、AI 词卡工作台。
4. **记忆复习**：到期队列、翻面、释义/例句/搭配/词根/习语说明、0–5 评分。
5. **我的词库**：搜索、按词性筛选、SM-2 状态与完整词卡内容。
6. **专注森林**：计时环、能量进度、五档树种 SVG、成熟森林网格、结算奖励详情。

设置页负责 AI、MCP、外观与备份恢复。浏览器运行 Vite 时会使用明确标识的本地预览数据；Tauri 桌面环境始终调用真实 Rust 命令。

## 工程结构

```text
american-grove/
├── Cargo.toml                    # Rust workspace
├── package.json                  # React/Vite/Tailwind 与 Tauri CLI
├── crates/
│   ├── core-db/                  # 可独立测试的业务核心
│   │   ├── src/db/               # sm2, forest, courses, settings, backup
│   │   ├── src/ingest/           # pdf, docx, srt, little_fox_importer
│   │   ├── src/ai/               # llm_client, schema_validator
│   │   ├── src/mcp/              # router, http_server, stdio_server
│   │   └── tests/core_contract.rs
│   └── mcp-server/               # american-grove-mcp stdio 可执行文件
├── migrations/
│   ├── 0001_init.sql
│   └── 0002_fts.sql
├── seeds/seed_dev.sql
├── src-tauri/                    # Tauri 应用、命令桥接、托盘、通知、Keychain
├── src/                          # React 界面
├── skills/american-grove-coach/  # 给外部 Agent 的 MCP 使用说明
├── scripts/generate_icon.py      # 无外部素材的确定性图标生成
└── .github/workflows/macos-universal-release.yml
```

## 本地开发

要求 macOS 11+、Xcode Command Line Tools、Node.js 20+、Rust stable。Universal 构建还需安装两个 Rust 目标：

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm ci
npm run tauri dev
```

仅检查界面（使用浏览器预览数据）：

```bash
npm run dev             # http://127.0.0.1:1420
npm run build           # TypeScript 严格检查 + Vite 生产构建
```

运行 Rust 测试：

```bash
cargo test --workspace
```

`core-db/tests/core_contract.rs` 覆盖 14 组契约：WAL/外键、SM-2、幂等合并、森林结算与奖励、AI Schema、Keychain 抽象与无明文落盘、本地 HTTP 模拟服务的 AI 入库与非法 JSON 原子拒绝、SRT/DOCX/PDF 提取、文件夹与 ZIP 导入、FTS、AB 重启恢复、自定义 CRUD、备份恢复、MCP HTTP 鉴权与五工具、并发写、10,000 词卡到期查询索引与 50ms 预算。

## 构建 macOS Universal

```bash
npm run build:universal
```

该脚本通过 `RUSTFLAGS=--remap-path-prefix` 把本机家目录与 checkout 路径映射为公开的 `/home/builder` 与 `/workspace`，避免依赖 panic 路径或调试元数据进入公开二进制。也可直接运行 Tauri CLI，但公开分发前应使用脚本并扫描最终二进制：

```bash
python3 scripts/check_public_hygiene.py \
  --binary target/universal-apple-darwin/release/american-grove
```

主要交付物：

```text
target/universal-apple-darwin/release/bundle/dmg/American Grove_0.2.0_universal.dmg
```

Tauri 在生成 DMG 后会清理中间 `.app`。需要单独保留 `.app` 时，把 `--bundles dmg` 改为 `--bundles app`。验证 DMG 内可执行文件同时包含 Intel 与 Apple Silicon：

```bash
MOUNT=$(mktemp -d /tmp/american-grove-dmg.XXXXXX)
hdiutil attach "target/universal-apple-darwin/release/bundle/dmg/American Grove_0.2.0_universal.dmg" \
  -mountpoint "$MOUNT" -nobrowse -quiet
lipo -archs "$MOUNT/American Grove.app/Contents/MacOS/american-grove"
# x86_64 arm64
hdiutil detach "$MOUNT" -quiet
```

带版本标签 `v*.*.*` 的 GitHub Actions 会使用 Tauri Action 创建草稿 Release；PR 与手动触发只生成未签名 DMG 工件。正式分发时在仓库 Secrets 配置 `APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`APPLE_SIGNING_IDENTITY`、`APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID`，工作流会用 `codesign` 与 `spctl` 验证签名与公证。本地未配置证书时产物没有开发者签名，适合开发验收。

## 导入约定

支持选择一个文件夹或 `.zip`。导入内容会复制到：

```text
~/Library/Application Support/com.americangrove.grove/library/import-…
```

常见结构会自动识别：

```text
Bird and Kip/
└── Level 2/
    ├── Episode 01/
    │   ├── video.mp4
    │   ├── captions.srt
    │   └── teacher_notes.docx
    └── Episode 02/
        ├── audio.m4a
        └── Episode 02.srt
```

级别目录支持 `Level 2`、`L2`、`Book 1`、`Grade 3`、`Stage 2`、`Unit 4` 等名称。同一集文件夹中的音视频与文档自动归入一课；平铺目录下同名的 `ep01.mp4` 与 `ep01.srt` 会归入同一课。也可以直接选择某一级别目录，应用会从父目录补全课程名并强制归入该级别。ZIP 只接受安全的相对路径，文件数量上限 3,000，解压数据上限 1 GiB。

SRT/VTT 会去掉时间码、序号和标记；DOCX 读取 `word/document.xml` 文本；PDF 用 `pdf-extract` 提取可选中文本。纯图片扫描 PDF 没有可提取文字，需要先做 OCR；视频/音频编码能否播放取决于 macOS WKWebView 支持的媒体格式（推荐 H.264/AAC MP4/M4A 与 WAV/MP3）。

## 课程管理与同步模型

- **软件受管书库**：每门课程在应用数据目录中拥有 `library/courses/series-…`（导入课程沿用匹配的 `library/import-…` 镜像），手动上传的文件始终先安全复制到受管书库。
- **绑定本地文件夹**：导入文件夹后自动保存外部根目录；自建课程可点击“绑定本地文件夹”，把受管内容推送到电脑目录或吸收其中已有内容。应用不会把外部文件夹当成唯一副本。
- **三方同步**：每个素材记录上次成功同步的 SHA-256。同步比较外部、软件和基线：仅一边变化时自动拉取或推送；外部重命名通过相同校验和识别并保留素材 id、AB 片段与复习关联。
- **冲突选择**：外部与软件同时修改、或一边删除而另一边修改时，两侧文件都保持不变并进入冲突队列。用户可逐个选择“以外部文件夹为准”或“以软件内容为准”，胜出版本会原子写回另一侧并刷新全文索引。
- **自动同步**：自动同步关闭时仅手动触发；开启后按课程设定 5 分钟、15 分钟、30 分钟、1 小时、6 小时或每天的间隔检查。自动同步遇到冲突不会擅自覆盖，而是保留队列并发送 macOS 通知。
- **文件重命名**：课程树显示每个课时的真实文件名。应用内重命名会同时修改受管文件和绑定的外部文件；重命名前检查目标冲突，数据库失败时回滚文件系统操作。
- **等级与课程资料**：课程已有 `description/cover_path`；分级使用独立 `level_profiles` 侧表保存可选简介和封面。封面会复制到 `library/covers`，不依赖用户原始图片路径。

核心契约测试位于 `crates/core-db/tests/course_sync_contract.rs`，覆盖手动建课、批量上传与分组、封面/简介、备份恢复、外部新增/修改/删除/重命名、双向推送与回写、两类冲突选择以及自动同步间隔。

### Level 级多层级目录

- 未关联的 Level 显示“关联本地文件夹”；关联后应用在 `library/levels/series-…/level-…` 建立受管镜像。
- 本地目录直接与 Level 根对应，不强制改写为固定结构；例如 `Course A/Audio/lesson.mp3`、`Course A/Video/lesson.mp4`、`Course A/Words/words.pdf`、`Course B/Text/notes.txt` 会按真实层级显示。
- 文件按最上层目录自动映射到可打开的 Lesson（根目录文件归入 `Root Files`），更深的目录只作为展示与管理层级保留。
- 每个 Level 可独立设置自动同步开关与间隔；手动同步递归对齐文件、空目录、修改、删除与冲突。
- 可在任意选中的嵌套文件夹中批量上传，也可创建或重命名文件夹；这些操作会同步到软件镜像与关联本地目录。
- 冲突期间两边文件都保留，用户逐项选择“以本地文件夹为准”或“以软件内容为准”。

## AI 配置

在「设置 → AI 美语教练」填写：

- Base URL：`https://…`；仅额外允许 `http://127.0.0.1` 或 `http://localhost` 本地网关；可填到 `/v1` 或完整 `/chat/completions`。
- 模型：例如 `gpt-4o-mini`，以你的服务商实际模型名为准。
- API Key：通过 `/usr/bin/security` 写入登录 Keychain 的服务 `com.americangrove.app.llm`、账户 `api-key`。

也可用环境变量 `AMERICAN_GROVE_LLM_API_KEY` 或 `OPENAI_API_KEY` 供开发/自动化临时使用；环境变量不会写入磁盘。Keychain 优先于环境变量。

AI 返回必须是单个原始 JSON 对象，不允许 Markdown 围栏或额外说明。字段集合、枚举、嵌套对象键、非空释义与至少一个例句均被验证。结果先通过校验再调用入库事务；失败时不会出现半张卡或脏 JSON。

## MCP 接入

应用启动后自动监听 `127.0.0.1:39120`，状态与 URL 在设置页可见。Token 是 32 字节随机数的十六进制表示，保存在 Keychain 服务 `com.americangrove.app.mcp`、账户 `bearer-token`。

HTTP 示例（`<token>` 替换为设置页显示的 Token）：

```bash
curl -sS http://127.0.0.1:39120/mcp \
  -H "Authorization: Bearer <token>" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

缺少或错误 Token 返回 HTTP 401 和 `ERR_MCP_UNAUTHORIZED`。HTTP 处理器不接受 host 参数，绑定地址写死为 IPv4 回环，没有 CORS 通配或公网监听。

stdio MCP 客户端配置：

```json
{
  "mcpServers": {
    "american-grove": {
      "command": "/Applications/American Grove.app/Contents/MacOS/american-grove",
      "args": ["--mcp-stdio"]
    }
  }
}
```

开发时可改用 `cargo build --release -p american-grove-mcp` 生成的 `target/release/american-grove-mcp`。`AMERICAN_GROVE_DB` 可覆盖默认数据库路径。stdio 的 stdout 只写 JSON-RPC，每行一条；诊断只写 stderr。

## 数据、备份与恢复

默认数据路径：

```text
~/Library/Application Support/com.americangrove.grove/american_grove.sqlite3
```

每个 SQLite 连接启用 `foreign_keys = ON`、`journal_mode = WAL`、`busy_timeout = 5000`。进程内所有写命令与 HTTP MCP 共享同一个 `AppState.write_lock`；跨进程 stdio 依靠 WAL 与忙等待。10,000 条基准测试验证到期查询命中 `idx_flashcards_due_at`。

设置页「导出快照」使用 `VACUUM INTO` 写临时文件后原子替换目标，避免留下半份备份。「恢复快照」流程：

1. 以只读方式执行 `PRAGMA quick_check`、必需表检查与 `PRAGMA foreign_key_check`。
2. 将备份 `ATTACH` 到主连接，在单个事务中先删子表再复制全部业务表。
3. 提交前再次检查外键；失败自动回滚。
4. 提交后执行 `DETACH`、恢复 `foreign_keys = ON` 并重建 FTS5 索引。

API Key 与 MCP Token 不属于 SQLite，因此不会出现在导出文件中。恢复后应用仍使用当前 Keychain 密钥；若备份中的 MCP 端口配置不同，重启应用生效。

## 业务规则细节

- **SM-2**：`q < 3` 时 repetitions 归零、interval 为 1 天、lapses +1，EF 按公式变化且不低于 1.3；`q >= 3` 时前两次间隔为 1、6 天，之后为 `round(max(旧间隔,1) × 新EF)`。评分、刷新词卡与写 review_logs 在同一事务中完成。
- **幂等词卡**：词条以小写、去首尾并折叠连续空白后的形式唯一；智能撇号归一为 `'`。已存在时只合并非重复例句/语境与新字段，不触碰 ease_factor、interval_days、repetitions、lapses 或 due_at。
- **专注结算**：每个成功完成的会话基础 +10；会话时间窗内 review_logs ≥5 或 ab_segments ≥2，奖励 +3；达到树种能量即成熟并释放唯一 growing 槽位，新树苗从 0 能量开始。重复结算同一 session 返回 `ERR_DB_CONSTRAINT`。
- **通知**：后台每 30 秒扫描一次到期 id；只有出现尚未提醒过的到期卡片时才发通知，避免重复骚扰。点击通知或托盘「开始今日复习」会显示主窗口并跳转复习页。

## 已知边界

- 首期只构建与测试 macOS；源码未为 Windows/Linux 提供产品支持。
- 不包含在线爬虫、Little Fox 官网登录抓取、云同步或多人词库；导入只处理你本地有权使用的素材。
- 不包含托管 LLM Key；需要用户自行配置 OpenAI 兼容服务。断网时课程、播放器、复习、森林、备份与 MCP 查询均可用，只有新建 AI 词卡需要网络。
- 没有 OCR、视频转码或代码签名证书；扫描 PDF 和 WKWebView 不支持的媒体编码需先转换。
- 当前为 `0.2.0` 版本，未配置开发者证书时 macOS 可能提示确认打开未公证应用。

## 公开协作与隐私卫生

提交身份使用 GitHub noreply 地址；源码、Issue、讨论与 PR 不包含个人邮箱、住址、真实密钥、本机绝对路径或个人学习数据。`npm run check:privacy` 会扫描所有已跟踪文本；Universal 构建与 CI 会额外扫描最终 Mach-O。规则与发布清单见 [CONTRIBUTING.md](CONTRIBUTING.md)，安全报告方式见 [SECURITY.md](SECURITY.md)。

## 许可证

[MIT](LICENSE)

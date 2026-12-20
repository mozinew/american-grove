# Contributing to American Grove

感谢你愿意改进 American Grove。公开仓库里的源码、提交记录、Issue、PR、讨论、截图与 Release 附件都应当可以长期公开。

## 开始之前

1. 使用 GitHub 的 noreply 邮箱配置提交身份：本地部分由数字 ID 与 GitHub 用户名组成，域名使用 GitHub 公开的 `users.noreply.github.com`；不要使用私人邮箱。
2. 阅读 [README.md](README.md)，并在本地运行：

   ```bash
   npm ci
   npm run check:privacy
   cargo test --workspace
   npm run build
   ```

3. 一个 PR 尽量只解决一个明确问题，并在描述中写出行为变化、验证命令与仍存在的限制。

## 不得进入公开仓库的内容

- 真实 API Key、MCP Token、GitHub Token、证书、私钥、签名密码或 `.env` 文件。测试必须使用明确无效的假值。
- 个人邮箱、住址、电话号码、学校/公司内部账号、聊天记录或任何无关的个人资料。
- 含本机用户名的绝对路径，例如 `/Users/<your-name>/...`。源码使用相对路径、`$HOME` 或标准 macOS 目录变量。
- 本地 SQLite 数据库、Keychain 导出、学习记录、个人课程素材、录音、截图中的私人信息。
- `输出/`、`发布/`、`work/`、DMG、`.app`、证书与本地环境目录。这些路径已被 `.gitignore` 排除；Release 二进制只上传到 GitHub Releases。

## 发布前隐私检查

`npm run check:privacy` 会扫描所有已跟踪文本文件，检查常见凭据格式、邮箱与本机家目录路径。Universal 构建脚本会把 Cargo 与依赖的 panic/debug 路径重映射为公开的 `/home/builder` 和 `/workspace`：

```bash
npm run build:universal
python3 scripts/check_public_hygiene.py \
  --binary target/universal-apple-darwin/release/american-grove
```

请先暂存改动，再运行卫生检查，因为脚本只检查 `git ls-files` 中的文件。CI 会在测试前检查文本，并在 DMG 架构验证时扫描最终 Universal 二进制。

## 代码与测试约定

- Rust 代码使用 `cargo fmt` 格式化；不要用 `unsafe` 绕过 SQLite 事务或 MCP 鉴权。
- 修改 SM-2、专注奖励、幂等词卡、导入、AI Schema、备份或 MCP 行为时，必须同步更新 `crates/core-db/tests/core_contract.rs` 中对应的契约测试。
- 前端保持 TypeScript 严格模式，提交前运行 `npm run build`。
- 任何新的日志、错误详情、遥测或 AI Prompt 都不得包含密钥、原始凭据或本机用户名路径。

## 安全问题

不要在公开 Issue 中粘贴漏洞利用细节、真实密钥或个人数据。请使用仓库的 GitHub Security Advisory 私密报告功能。

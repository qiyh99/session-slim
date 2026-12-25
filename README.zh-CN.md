<div align="center">

<img src="assets/app_icon_src.png" width="112" alt="SessionSlim 图标" />

# SessionSlim

**拯救「污染」的 AI 会话 —— 删除拒答与报错，让卡死/降级的对话恢复正常**

> **为什么需要 SessionSlim？** Agent 一旦在会话里出现拒答，这条记录就会留在上下文中不断拉偏后续回复；多次拒答后，整个会话几乎再也得不到正常答复。Claude Code 触发降级模型时也是同理。**只要精准删掉拒答、报错和异常轮次，原有会话就能立刻恢复正常使用，无需重开上下文。**

用轻量的 Rust 核心与原生桌面 UI（零 WebView），一键清理、回滚、迁移并双向同步 **Claude Code**（`.jsonl`）与 **Antigravity**（`.db`）会话记录。

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Core-Rust-orange.svg)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Linux-brightgreen.svg)](#安装与构建)

<br />

<img src="assets/preview.png" width="900" alt="SessionSlim 界面预览" />

</div>

---

## 核心功能

- **会话一键瘦身**
  - **Claude Code（`.jsonl`）**：剔除冗余附件、空白记录、报错信息与无效膨胀内容，保留干净对话上下文，减少频繁压缩。
  - **Antigravity（`.db`）**：无损 Protobuf 线格式修补，自动重排 SQLite 全量索引（`steps`、`gen_metadata`、`executor_metadata`、`parent_references`），执行 `VACUUM` 并校验数据完整性。
- **可视化消息检查器**
  - 左侧按可折叠的**项目文件夹**分类，并清晰展示**子代理层级归属**。
  - 右侧面板展示完整消息详情，支持逐条勾选删除或保留，告别盲删。
  - 顶部 **Slim Meter** 直观显示干净上下文、报错与噪音占比。
- **报错救援与版本回滚**
  - 支持将卡死或异常的 Antigravity 会话回滚到指定历史步骤。
  - 一键删除导致会话无法继续的报错步骤。
- **跨项目移动（含子代理级联）**
  - 支持将 Claude Code 会话移动到目标项目目录。
  - 移动 Antigravity 会话时，**自动级联迁移所有下属子代理会话**，不会遗留孤儿会话。
- **双向实时同步（`Claude Code ↔ Antigravity`）**
  - 支持将干净对话在 Claude Code `.jsonl` 与 Antigravity `.db` 之间互相同步。
  - 自动创建对应的 Antigravity 项目文件夹，并更新 `conversation_summaries.db` 与 `agyhub_summaries_proto.pb`。
  - 开启后台监听（`session-slim watch`）后，仅对**已建立绑定关系**的会话对进行实时同步，内置 FNV-1a 去重与防回环标记。
- **安全机制**
  - 修改前默认自动生成 `.bak.*` 备份。
  - 写入 Antigravity 数据库或汇总缓存前，提供优雅退出 → 写入 → 自动重启保护，避免内存状态覆盖磁盘数据。
- **原生桌面 UI（零 WebView）**
  - **macOS**：原生 SwiftUI 应用（`SessionSlim.app`），通过纯 JSON RPC 桥接 Rust 核心。
  - **Windows / Linux**：基于 `eframe`/`egui` 的原生跨平台 GUI（`session-slim gui`），内置中文字体自动回退。

---

## 平台支持

| 平台 | 命令行（`cc` / `agy` / `watch`） | 原生图形界面 |
| :--- | :---: | :---: |
| **macOS**（Apple Silicon / Intel） | 支持 | SwiftUI（`SessionSlim.app`）与 `egui` |
| **Windows**（x86_64） | 支持 | `eframe`/`egui`（`session-slim.exe gui`） |
| **Linux**（x86_64） | 支持 | `eframe`/`egui`（`session-slim gui`） |

> 每次推送 `v*` 标签时，GitHub Actions 会自动构建并发布 macOS 与 Windows 的安装包/可执行文件。

---

## 快速开始

### 命令行用法

```bash
# 启动跨平台原生 GUI（Windows / Linux / macOS）
session-slim gui

# Claude Code 会话管理
session-slim cc list
session-slim cc clean --dry-run

# Antigravity 会话管理
session-slim agy list
session-slim agy prune <会话ID> --drop-errors --dry-run
session-slim agy rollback <会话ID> --to-step 12

# 启动已绑定会话对的双向实时同步
session-slim watch --interval-ms 1500
```

也可创建名为 `cc-slim`、`agy-slim` 的软链接指向 `session-slim`，方便直接调用对应子命令。

---

## 安装与构建

### 环境依赖

- [Rust](https://rustup.rs/)（stable 工具链）
- 仅构建 macOS SwiftUI 前端时需要：Xcode Command Line Tools（`swiftc`）

### 构建 Rust 核心与跨平台 GUI（macOS / Windows / Linux）

```bash
git clone https://github.com/qiyh99/session-slim.git
cd session-slim
cargo build --release
```

构建产物位置：
- macOS / Linux：`target/release/session-slim`
- Windows：`target\release\session-slim.exe`

**Windows 启动 GUI：**
```powershell
.\target\release\session-slim.exe gui
```

### 运行测试

```bash
cargo test
```

### 构建 macOS 原生 SwiftUI 前端

```bash
swiftc -O -parse-as-library macos/SessionSlimApp.swift -o SessionSlim \
  -framework AppKit -framework SwiftUI -framework UniformTypeIdentifiers
```

---

## 安全说明

- 本工具仅操作本地会话目录：`~/.claude/projects/` 与 `~/.gemini/antigravity/`（Windows 为 `%USERPROFILE%\.claude\projects\` 与 `%USERPROFILE%\.gemini\antigravity\`）。
- 建议保持默认自动备份开启（写入前会自动生成 `.bak.*`）。
- 修改 Antigravity 数据库前请先关闭客户端；macOS GUI 已内置优雅退出与自动重启流程，CLI 也会检测活跃 WAL 与占用状态。
- **实时同步范围**：`session-slim watch` 只同步你手动建立绑定关系的会话对，绑定配置保存在 `~/.session-slim/sync_links.json`。

---

## 开源协议

MIT License — 详见 [LICENSE](LICENSE)。

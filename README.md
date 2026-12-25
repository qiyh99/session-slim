<div align="center">

<img src="assets/app_icon_src.png" width="112" alt="SessionSlim Mascot Icon" />

# SessionSlim

**Rescue "Poisoned" AI Sessions — Remove Refusals, Errors & Bloat to Restore Normal Replies**

> **Why SessionSlim?** Once an AI agent refuses a request, the refusal stays in context and makes future replies degrade rapidly — after repeated refusals, the session becomes nearly unusable. The same happens when Claude Code silently falls back to a degraded model. **Delete the refusals, errors, and bad turns, and the conversation works normally again.**

Clean, prune, reorganize, and sync **Claude Code** (`.jsonl`) and **Antigravity** (`.db`) conversation sessions with a lightweight Rust core and native desktop UIs — no WebView required.

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Core-Rust-orange.svg)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Linux-brightgreen.svg)](#installation--build)

<br />

<img src="assets/preview.png" width="900" alt="SessionSlim UI Preview" />

</div>

---

## Features

- **Slim & Optimize Sessions**
  - **Claude Code (`.jsonl`)**: Remove noisy attachments, empty entries, errors, and redundant bloat while keeping your clean conversation history intact.
  - **Antigravity (`.db`)**: Lossless Protobuf wire-level editing with full SQLite index renumbering (`steps`, `gen_metadata`, `executor_metadata`, `parent_references`), `VACUUM`, and automatic integrity verification.
- **Visual Message Inspector**
  - Browse sessions grouped by collapsible **project folders** and tree-ordered **subagents**.
  - Inspect full message details in the right pane before selectively deleting or keeping individual entries.
  - **Slim Meter** shows clean context vs. errors vs. noise at a glance.
- **Rollback & Error Rescue**
  - Roll back corrupted or stuck Antigravity conversations to an earlier clean step.
  - One-click deletion of error steps that cause sessions to stall.
- **Cross-Project Move**
  - Move Claude Code sessions between project folders.
  - Move Antigravity sessions between projects with **cascading subagent migration** so child conversations move automatically with their parent.
- **Bidirectional Live Sync (`Claude Code ↔ Antigravity`)**
  - Sync clean conversation turns between Claude Code `.jsonl` and Antigravity `.db` in either direction.
  - Automatically registers matching Antigravity project folders and updates `conversation_summaries.db` & `agyhub_summaries_proto.pb`.
  - Optional background watcher (`session-slim watch`) keeps **linked** pairs synced with FNV-1a deduplication and echo-loop prevention.
- **Safety First**
  - Automatic `.bak` backups before destructive writes.
  - Graceful Antigravity quit → write → relaunch guard when modifying live Antigravity databases or summary caches.
- **Zero WebView Native UIs**
  - **macOS**: Native SwiftUI app (`SessionSlim.app`) powered by the Rust JSON RPC bridge.
  - **Windows & Linux**: Native cross-platform desktop GUI (`session-slim gui`) built with `eframe`/`egui` + automatic CJK font detection.

---

## Supported Platforms

| Platform | CLI (`cc` / `agy` / `watch`) | Native GUI |
| :--- | :---: | :---: |
| **macOS** (Apple Silicon & Intel) | Yes | SwiftUI (`SessionSlim.app`) & `egui` |
| **Windows** (x86_64) | Yes | `eframe`/`egui` (`session-slim.exe gui`) |
| **Linux** (x86_64) | Yes | `eframe`/`egui` (`session-slim gui`) |

> Prebuilt binaries for macOS and Windows are generated automatically by GitHub Actions on tagged releases.

---

## Quick Start

### CLI Usage

```bash
# Launch the cross-platform native GUI (Windows / Linux / macOS)
session-slim gui

# Claude Code sessions
session-slim cc list
session-slim cc clean --dry-run

# Antigravity sessions
session-slim agy list
session-slim agy prune <conversation-id> --drop-errors --dry-run
session-slim agy rollback <conversation-id> --to-step 12

# Start bidirectional live sync watcher for linked session pairs
session-slim watch --interval-ms 1500
```

You can also create symlinks named `cc-slim` and `agy-slim` pointing to `session-slim` for shorter CLI invocations.

---

## Installation & Build

### Prerequisites

- [Rust](https://rustup.rs/) (stable toolchain)
- macOS SwiftUI frontend only: Xcode Command Line Tools (`swiftc`)

### Build the Rust Core & Cross-Platform GUI (macOS / Windows / Linux)

```bash
git clone https://github.com/qiyh99/session-slim.git
cd session-slim
cargo build --release
```

The binary will be available at:
- macOS / Linux: `target/release/session-slim`
- Windows: `target\release\session-slim.exe`

On **Windows**, run:
```powershell
.\target\release\session-slim.exe gui
```

### Run Tests

```bash
cargo test
```

### Build the Native macOS SwiftUI App

```bash
swiftc -O -parse-as-library macos/SessionSlimApp.swift -o SessionSlim \
  -framework AppKit -framework SwiftUI -framework UniformTypeIdentifiers
```

---

## Safety Notes

- SessionSlim modifies local session files under `~/.claude/projects/` and `~/.gemini/antigravity/` (or `%USERPROFILE%\.claude\projects\` and `%USERPROFILE%\.gemini\antigravity\` on Windows).
- Always keep automatic backups enabled (`.bak.*` files are created by default).
- Close Antigravity before modifying its SQLite databases — the macOS GUI handles quit/write/relaunch automatically, and the CLI checks for active locks / WAL files.
- **Live Sync scope**: Only session pairs you explicitly link via sync are monitored by `session-slim watch`. Sync link metadata is stored in `~/.session-slim/sync_links.json`.

---

## License

MIT License — see [LICENSE](LICENSE).

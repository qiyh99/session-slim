<div align="center">

<img src="assets/app_icon_src.png" width="112" alt="SessionSlim アイコン" />

# SessionSlim

**「汚染された」AI セッションを復旧 — 拒否応答・エラーを削除して正常な会話を取り戻す**

> **なぜ SessionSlim が必要？** エージェントが一度回答を拒否すると、その履歴がコンテキストに残り、以降の応答品質が急激に低下します。拒否が重なるとセッションはほぼ使い物にならなくなり、Claude Code のモデル劣化（フォールバック）でも同じ問題が起きます。**拒否応答やエラー履歴をピンポイントで削除すれば、セッションをやり直さずに元の正常な状態へ復旧できます。**

軽量の Rust コアとネイティブデスクトップ UI（WebView 不使用）で、**Claude Code**（`.jsonl`）と **Antigravity**（`.db`）の会話セッションを安全に整理・軽量化・移行・双方向同期します。

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Core-Rust-orange.svg)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Linux-brightgreen.svg)](#インストールとビルド)

<br />

<img src="assets/preview.png" width="900" alt="SessionSlim UI プレビュー" />

</div>

---

## 主な機能

- **セッションの自動軽量化**
  - **Claude Code（`.jsonl`）**: 不要な添付データ、空エントリ、エラー、肥大化したノイズを除去し、クリーンな会話履歴を保持します。
  - **Antigravity（`.db`）**: ロスレス Protobuf 編集により SQLite インデックス（`steps`、`gen_metadata`、`executor_metadata`、`parent_references`）を完全に再採番し、`VACUUM` と整合性チェックを実行します。
- **ビジュアルメッセージインスペクター**
  - 折りたたみ可能な**プロジェクトフォルダ**と、ツリー構造の**サブエージェント**表示に対応。
  - 右ペインで各メッセージの詳細を確認してから、個別に保持・削除できます。
  - **Slim Meter** でクリーンなコンテキスト・エラー・ノイズの割合をひと目で把握できます。
- **ロールバック & エラー修復**
  - 停止・破損した Antigravity セッションを指定した過去ステップへロールバックできます。
  - セッションを詰まらせるエラーステップをワンクリックで削除できます。
- **プロジェクト間移動（サブエージェント連動）**
  - Claude Code セッションを別プロジェクトフォルダへ移動できます。
  - Antigravity セッション移動時には、**子サブエージェントも自動的に一括移動**されます。
- **双方向リアルタイム同期（`Claude Code ↔ Antigravity`）**
  - Claude Code `.jsonl` と Antigravity `.db` の間でクリーンな会話を双方向に同期します。
  - 対応する Antigravity プロジェクトを自動登録し、`conversation_summaries.db` と `agyhub_summaries_proto.pb` を更新します。
  - `session-slim watch` により、**リンク済みペアのみ**を FNV-1a 重複排除・ループ防止付きでリアルタイム同期します。
- **安全設計**
  - 破壊的変更の前に `.bak.*` バックアップを自動作成。
  - Antigravity の DB 更新時には、安全な終了 → 書き込み → 再起動ガードを実行します。
- **ネイティブ GUI（WebView 不使用）**
  - **macOS**: Rust JSON RPC ブリッジと連携するネイティブ SwiftUI アプリ（`SessionSlim.app`）。
  - **Windows / Linux**: `eframe`/`egui` 製のネイティブクロスプラットフォーム GUI（CJK フォント自動検出対応）。

---

## 対応プラットフォーム

| プラットフォーム | CLI（`cc` / `agy` / `watch`） | ネイティブ GUI |
| :--- | :---: | :---: |
| **macOS**（Apple Silicon / Intel） | 対応 | SwiftUI（`SessionSlim.app`） / `egui` |
| **Windows**（x86_64） | 対応 | `eframe`/`egui`（`session-slim.exe gui`） |
| **Linux**（x86_64） | 対応 | `eframe`/`egui`（`session-slim gui`） |

---

## クイックスタート

```bash
# クロスプラットフォームネイティブ GUI を起動（Windows / Linux / macOS）
session-slim gui

# Claude Code セッション管理
session-slim cc list
session-slim cc clean --dry-run

# Antigravity セッション管理
session-slim agy list
session-slim agy prune <conversation-id> --drop-errors --dry-run
session-slim agy rollback <conversation-id> --to-step 12

# リンク済みペアの双方向リアルタイム同期を開始
session-slim watch --interval-ms 1500
```

---

## インストールとビルド

```bash
git clone https://github.com/qiyh99/session-slim.git
cd session-slim
cargo build --release
```

生成されるバイナリ:
- macOS / Linux: `target/release/session-slim`
- Windows: `target\release\session-slim.exe`

```bash
# テスト実行
cargo test
```

Windows で GUI を起動する場合:
```powershell
.\target\release\session-slim.exe gui
```

---

## 安全上の注意

- 操作対象はローカルの `~/.claude/projects/` および `~/.gemini/antigravity/`（Windows では `%USERPROFILE%\` 配下）です。
- 自動バックアップ（`.bak.*`）は有効にしたまま使用することをおすすめします。
- Antigravity の DB を変更する際は、事前にクライアントを終了してください。
- `session-slim watch` は手動でリンクしたセッションペアのみを同期します（設定保存先: `~/.session-slim/sync_links.json`）。

---

## ライセンス

MIT License — 詳細は [LICENSE](LICENSE) をご覧ください。

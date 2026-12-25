use crate::agy::{self, PruneArgs, RollbackArgs};
use crate::cc::{self, CcCleanArgs};
use anyhow::Result;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke, Vec2};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Cc,
    Agy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Errors,
    Noise,
}

#[derive(Clone)]
struct CcSession {
    project: String,
    project_label: String,
    title: String,
    subtitle: String,
    id: String,
    path: String,
    size_bytes: u64,
    lines: usize,
    busy: bool,
}

#[derive(Clone)]
struct CcItem {
    pos: usize,
    uuid: String,
    kind: String,
    bytes: u64,
    is_error: bool,
    is_refusal: bool,
    is_thinking_only: bool,
    has_image: bool,
    preview: String,
}

#[derive(Clone)]
struct AgySession {
    id: String,
    title: String,
    agent_name: String,
    workspace: String,
    project_id: String,
    parent_id: String,
    parent_title: String,
    nesting_depth: i64,
    size_bytes: u64,
    steps: i64,
    errors: i64,
    scratch_bytes: u64,
    wal_active: bool,
}

#[derive(Clone)]
struct AgyStep {
    idx: i64,
    step_type: i64,
    type_name: String,
    bytes: u64,
    is_error: bool,
    preview: String,
}

#[derive(Clone)]
struct AgyProject {
    project_id: String,
    label: String,
    workspace_uri: String,
}

struct DetailSection {
    label: String,
    text: String,
    is_error: bool,
}

struct DetailView {
    id: String,
    title: String,
    meta: String,
    sections: Vec<DetailSection>,
}

#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    panel: Color32,
    card: Color32,
    card_hover: Color32,
    selected_bg: Color32,
    err_bg: Color32,
    view_bg: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    accent_soft: Color32,
    danger: Color32,
    warn: Color32,
    ok: Color32,
}

fn light_palette() -> Palette {
    Palette {
        bg: Color32::from_rgb(244, 246, 250),
        panel: Color32::from_rgb(255, 255, 255),
        card: Color32::from_rgb(255, 255, 255),
        card_hover: Color32::from_rgb(248, 250, 252),
        selected_bg: Color32::from_rgb(235, 243, 255),
        err_bg: Color32::from_rgb(254, 242, 242),
        view_bg: Color32::from_rgb(236, 253, 245),
        border: Color32::from_rgb(226, 232, 240),
        text: Color32::from_rgb(24, 30, 44),
        muted: Color32::from_rgb(100, 116, 139),
        accent: Color32::from_rgb(37, 99, 235),
        accent_soft: Color32::from_rgb(219, 234, 254),
        danger: Color32::from_rgb(220, 38, 38),
        warn: Color32::from_rgb(217, 119, 6),
        ok: Color32::from_rgb(22, 163, 74),
    }
}

fn dark_palette() -> Palette {
    Palette {
        bg: Color32::from_rgb(24, 26, 32),
        panel: Color32::from_rgb(31, 34, 42),
        card: Color32::from_rgb(38, 42, 52),
        card_hover: Color32::from_rgb(45, 50, 62),
        selected_bg: Color32::from_rgb(40, 58, 92),
        err_bg: Color32::from_rgb(66, 35, 40),
        view_bg: Color32::from_rgb(30, 62, 48),
        border: Color32::from_rgb(56, 62, 76),
        text: Color32::from_rgb(232, 236, 244),
        muted: Color32::from_rgb(148, 160, 178),
        accent: Color32::from_rgb(96, 165, 250),
        accent_soft: Color32::from_rgb(42, 62, 98),
        danger: Color32::from_rgb(248, 113, 113),
        warn: Color32::from_rgb(251, 191, 36),
        ok: Color32::from_rgb(74, 222, 128),
    }
}

struct App {
    tab: Tab,
    dark_mode: bool,
    force: bool,
    session_search: String,
    item_search: String,
    filter: Filter,
    collapsed_groups: HashSet<String>,

    cc_sessions: Vec<CcSession>,
    cc_projects: Vec<(String, String)>,
    selected_cc_path: Option<String>,
    cc_total_lines: usize,
    cc_active_count: usize,
    cc_size_bytes: u64,
    cc_active_tokens: u64,
    cc_items: Vec<CcItem>,
    cc_keep_thinking: bool,
    cc_keep_images: bool,
    cc_move_idx: usize,

    agy_sessions: Vec<AgySession>,
    agy_projects: Vec<AgyProject>,
    selected_agy_id: Option<String>,
    agy_total_steps: i64,
    agy_total_errors: i64,
    agy_turns_count: usize,
    agy_size_bytes: u64,
    agy_scratch_bytes: u64,
    agy_steps: Vec<AgyStep>,
    agy_only_errors: bool,
    agy_move_idx: usize,

    selected_ids: HashSet<String>,
    detail: Option<DetailView>,
    status_msg: String,
    status_is_err: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_cjk_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, false);

        let mut app = Self {
            tab: Tab::Cc,
            dark_mode: false,
            force: false,
            session_search: String::new(),
            item_search: String::new(),
            filter: Filter::All,
            collapsed_groups: HashSet::new(),

            cc_sessions: Vec::new(),
            cc_projects: Vec::new(),
            selected_cc_path: None,
            cc_total_lines: 0,
            cc_active_count: 0,
            cc_size_bytes: 0,
            cc_active_tokens: 0,
            cc_items: Vec::new(),
            cc_keep_thinking: false,
            cc_keep_images: false,
            cc_move_idx: 0,

            agy_sessions: Vec::new(),
            agy_projects: Vec::new(),
            selected_agy_id: None,
            agy_total_steps: 0,
            agy_total_errors: 0,
            agy_turns_count: 0,
            agy_size_bytes: 0,
            agy_scratch_bytes: 0,
            agy_steps: Vec::new(),
            agy_only_errors: false,
            agy_move_idx: 0,

            selected_ids: HashSet::new(),
            detail: None,
            status_msg: "就绪".to_string(),
            status_is_err: false,
        };
        app.reload_cc_sessions();
        app.reload_agy_sessions();
        app
    }

    fn set_ok(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_is_err = false;
    }

    fn set_err(&mut self, msg: impl Into<String>) {
        self.status_msg = msg.into();
        self.status_is_err = true;
    }

    fn reload_cc_sessions(&mut self) {
        let active_cwds = cc::active_claude_cwds();
        match cc::discover_jsonl_files() {
            Ok(files) => {
                self.cc_sessions = files
                    .into_iter()
                    .map(|(proj, p)| {
                        let size_bytes = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                        let meta = cc::extract_session_meta(&p).ok();
                        let (lines, title, subtitle) = match meta {
                            Some(m) => (m.lines, m.title, m.subtitle),
                            None => (0, String::new(), String::new()),
                        };
                        let busy = cc::is_project_busy(&proj, &active_cwds).is_some();
                        let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                        let project_label = proj
                            .trim_start_matches('-')
                            .split('-')
                            .last()
                            .unwrap_or(&proj)
                            .to_string();
                        CcSession {
                            project: proj,
                            project_label,
                            title,
                            subtitle,
                            id,
                            path: p.to_string_lossy().to_string(),
                            size_bytes,
                            lines,
                            busy,
                        }
                    })
                    .collect();
            }
            Err(e) => self.set_err(format!("加载 Claude Code 会话失败: {e:#}")),
        }
        if let Ok(projs) = cc::list_projects() {
            self.cc_projects = projs;
            if self.cc_move_idx >= self.cc_projects.len() {
                self.cc_move_idx = 0;
            }
        }
    }

    fn load_cc_messages(&mut self, path: &str) {
        self.selected_cc_path = Some(path.to_string());
        self.selected_ids.clear();
        self.detail = None;
        match cc::inspect_messages_json(&PathBuf::from(path)) {
            Ok(data) => {
                self.cc_total_lines = data["total_lines"].as_u64().unwrap_or(0) as usize;
                self.cc_active_count = data["active_count"].as_u64().unwrap_or(0) as usize;
                self.cc_size_bytes = data["size_bytes"].as_u64().unwrap_or(0);
                self.cc_active_tokens = data["active_tokens"].as_u64().unwrap_or(0);
                self.cc_items = data["items"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .map(|x| CcItem {
                                pos: x["pos"].as_u64().unwrap_or(0) as usize,
                                uuid: x["uuid"].as_str().unwrap_or("").to_string(),
                                kind: x["kind"].as_str().unwrap_or("").to_string(),
                                bytes: x["bytes"].as_u64().unwrap_or(0),
                                is_error: x["is_error"].as_bool().unwrap_or(false),
                                is_refusal: x["is_refusal"].as_bool().unwrap_or(false),
                                is_thinking_only: x["is_thinking_only"].as_bool().unwrap_or(false),
                                has_image: x["has_image"].as_bool().unwrap_or(false),
                                preview: x["preview"].as_str().unwrap_or("").to_string(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.set_ok(format!("已加载 {} 条活跃节点", self.cc_items.len()));
            }
            Err(e) => self.set_err(format!("读取会话失败: {e:#}")),
        }
    }

    fn reload_agy_sessions(&mut self) {
        match agy::list_sessions_json() {
            Ok(data) => {
                self.agy_sessions = data["sessions"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .map(|x| AgySession {
                                id: x["id"].as_str().unwrap_or("").to_string(),
                                title: x["title"].as_str().unwrap_or("").to_string(),
                                agent_name: x["agent_name"].as_str().unwrap_or("").to_string(),
                                workspace: x["workspace"].as_str().unwrap_or("").to_string(),
                                project_id: x["project_id"].as_str().unwrap_or("").to_string(),
                                parent_id: x["parent_id"].as_str().unwrap_or("").to_string(),
                                parent_title: x["parent_title"].as_str().unwrap_or("").to_string(),
                                nesting_depth: x["nesting_depth"].as_i64().unwrap_or(0),
                                size_bytes: x["size_bytes"].as_u64().unwrap_or(0),
                                steps: x["steps"].as_i64().unwrap_or(0),
                                errors: x["errors"].as_i64().unwrap_or(0),
                                scratch_bytes: x["scratch_bytes"].as_u64().unwrap_or(0),
                                wal_active: x["wal_active"].as_bool().unwrap_or(false),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            Err(e) => self.set_err(format!("加载 Antigravity 会话失败: {e:#}")),
        }
        if let Ok(pj) = agy::list_projects_json() {
            self.agy_projects = pj["projects"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter(|x| x["project_id"].as_str() != Some("default-cli-project"))
                        .map(|x| AgyProject {
                            project_id: x["project_id"].as_str().unwrap_or("").to_string(),
                            label: x["label"].as_str().unwrap_or("").to_string(),
                            workspace_uri: x["workspace_uri"].as_str().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            if self.agy_move_idx >= self.agy_projects.len() {
                self.agy_move_idx = 0;
            }
        }
    }

    fn load_agy_steps(&mut self, id: &str, only_errors: bool) {
        self.selected_agy_id = Some(id.to_string());
        self.agy_only_errors = only_errors;
        self.selected_ids.clear();
        self.detail = None;
        self.agy_scratch_bytes = self
            .agy_sessions
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.scratch_bytes)
            .unwrap_or(0);
        match agy::inspect_steps_json(id, only_errors, 0, 500) {
            Ok(data) => {
                self.agy_size_bytes = data["size_bytes"].as_u64().unwrap_or(0);
                self.agy_total_steps = data["total_steps"].as_i64().unwrap_or(0);
                self.agy_total_errors = data["total_errors"].as_i64().unwrap_or(0);
                self.agy_turns_count = data["turns"].as_array().map(|a| a.len()).unwrap_or(0);
                self.agy_steps = data["steps"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .map(|x| AgyStep {
                                idx: x["idx"].as_i64().unwrap_or(0),
                                step_type: x["step_type"].as_i64().unwrap_or(0),
                                type_name: x["type_name"].as_str().unwrap_or("").to_string(),
                                bytes: x["bytes"].as_u64().unwrap_or(0),
                                is_error: x["is_error"].as_bool().unwrap_or(false),
                                preview: x["preview"].as_str().unwrap_or("").to_string(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.set_ok(format!("已加载 {} 个步骤", self.agy_steps.len()));
            }
            Err(e) => self.set_err(format!("读取步骤失败: {e:#}")),
        }
    }

    fn open_cc_detail(&mut self, uuid: &str) {
        let Some(ref path) = self.selected_cc_path else { return };
        match cc::get_message_detail_json(&PathBuf::from(path), uuid) {
            Ok(d) => {
                let title = format!(
                    "{}{}",
                    d["type"].as_str().unwrap_or(""),
                    d["subtype"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(|s| format!(":{s}"))
                        .unwrap_or_default()
                );
                let meta = format!(
                    "UUID: {}...  |  {}  |  {}",
                    &uuid[..uuid.len().min(12)],
                    fmt_bytes(d["bytes"].as_u64().unwrap_or(0)),
                    d["timestamp"].as_str().unwrap_or("").replace('T', " ").chars().take(19).collect::<String>()
                );
                let sections = parse_sections(&d["sections"]);
                self.detail = Some(DetailView {
                    id: uuid.to_string(),
                    title,
                    meta,
                    sections,
                });
            }
            Err(e) => self.set_err(format!("读取详情失败: {e:#}")),
        }
    }

    fn open_agy_detail(&mut self, idx: i64) {
        let Some(ref id) = self.selected_agy_id else { return };
        match agy::get_step_detail_json(id, idx) {
            Ok(d) => {
                let title = format!(
                    "Step #{} · {}",
                    d["idx"].as_i64().unwrap_or(idx),
                    d["type_name"].as_str().unwrap_or("")
                );
                let eid = d.pointer("/meta/execution_id").and_then(|v| v.as_str()).unwrap_or("");
                let meta = format!(
                    "大小: {}  |  Status: {}  |  Exec: {}",
                    fmt_bytes(d["bytes"].as_u64().unwrap_or(0)),
                    d["status"].as_i64().unwrap_or(0),
                    &eid[..eid.len().min(8)]
                );
                let sections = parse_sections(&d["sections"]);
                self.detail = Some(DetailView {
                    id: idx.to_string(),
                    title,
                    meta,
                    sections,
                });
            }
            Err(e) => self.set_err(format!("读取步骤详情失败: {e:#}")),
        }
    }

    fn cc_auto_clean(&mut self, dry_run: bool) {
        let Some(path) = self.selected_cc_path.clone() else { return };
        let args = CcCleanArgs {
            target: None,
            all: false,
            min_mb: 0.0,
            dry_run,
            keep_thinking: self.cc_keep_thinking,
            keep_images: self.cc_keep_images,
            max_tool_chars: 1800,
            force: self.force,
            no_backup: false,
        };
        let p = PathBuf::from(&path);
        if !self.force && !dry_run {
            let proj = p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let active = cc::active_claude_cwds();
            if let Some(cwd) = cc::is_project_busy(&proj, &active) {
                self.set_err(format!("Claude Code 正在 {cwd} 中运行，请先退出或勾选「强制执行」"));
                return;
            }
        }
        match cc::clean_one_file(&p, &args) {
            Ok(s) => {
                if dry_run {
                    self.set_ok(format!(
                        "[预览] {} -> {} 行 | Tokens: ~{} -> ~{} | 报错/拒答 {}, thinking {}",
                        s.orig_lines, s.new_lines, s.orig_tokens_est, s.new_tokens_est,
                        s.dropped_err_or_refusal, s.dropped_thinking
                    ));
                } else {
                    self.set_ok(format!(
                        "优化完成！{} -> {} | Tokens: ~{} -> ~{}",
                        fmt_bytes(s.orig_bytes), fmt_bytes(s.new_bytes), s.orig_tokens_est, s.new_tokens_est
                    ));
                    self.reload_cc_sessions();
                    self.load_cc_messages(&path);
                }
            }
            Err(e) => self.set_err(format!("优化失败: {e:#}")),
        }
    }

    fn cc_auto_clean_all(&mut self) {
        let active = if self.force { Vec::new() } else { cc::active_claude_cwds() };
        let args = CcCleanArgs {
            target: None,
            all: true,
            min_mb: 1.0,
            dry_run: false,
            keep_thinking: self.cc_keep_thinking,
            keep_images: self.cc_keep_images,
            max_tool_chars: 1800,
            force: self.force,
            no_backup: false,
        };
        let mut ok_cnt = 0usize;
        let mut skip_cnt = 0usize;
        if let Ok(files) = cc::discover_jsonl_files() {
            for (proj, p) in files {
                if fs::metadata(&p).map(|m| m.len()).unwrap_or(0) < 1024 * 1024 {
                    continue;
                }
                if !self.force && cc::is_project_busy(&proj, &active).is_some() {
                    skip_cnt += 1;
                    continue;
                }
                if cc::clean_one_file(&p, &args).is_ok() {
                    ok_cnt += 1;
                }
            }
        }
        self.reload_cc_sessions();
        if let Some(ref p) = self.selected_cc_path.clone() {
            self.load_cc_messages(p);
        }
        self.set_ok(format!("批量优化完成：成功 {ok_cnt} 个，跳过运行中 {skip_cnt} 个"));
    }

    fn delete_selected(&mut self) {
        let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        match self.tab {
            Tab::Cc => {
                let Some(path) = self.selected_cc_path.clone() else { return };
                match cc::delete_uuids_from_file(&PathBuf::from(&path), &ids, self.force) {
                    Ok(s) => {
                        self.set_ok(format!(
                            "已删除 {} 条记录：{} -> {}",
                            s.dropped_err_or_refusal, fmt_bytes(s.orig_bytes), fmt_bytes(s.new_bytes)
                        ));
                        self.reload_cc_sessions();
                        self.load_cc_messages(&path);
                    }
                    Err(e) => self.set_err(format!("删除失败: {e:#}")),
                }
            }
            Tab::Agy => {
                let Some(id) = self.selected_agy_id.clone() else { return };
                let spec = ids.join(",");
                match agy::prune_conversation(PruneArgs {
                    id: id.clone(),
                    drop_errors: false,
                    drop_steps: Some(spec),
                    dry_run: false,
                    force: self.force,
                    no_backup: false,
                }) {
                    Ok(()) => {
                        self.set_ok("已删除选中步骤并重编全套索引");
                        self.reload_agy_sessions();
                        self.load_agy_steps(&id, self.agy_only_errors);
                    }
                    Err(e) => self.set_err(format!("删除失败: {e:#}")),
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = if self.dark_mode { dark_palette() } else { light_palette() };

        egui::TopBottomPanel::top("header")
            .exact_height(52.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .inner_margin(egui::Margin::symmetric(16.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("●").color(pal.accent).size(13.0));
                    ui.label(RichText::new("SessionSlim").color(pal.text).strong().size(15.5));
                    ui.add_space(18.0);

                    let cc_active = self.tab == Tab::Cc;
                    if pill_tab(ui, "Claude Code", cc_active, pal).clicked() && !cc_active {
                        self.tab = Tab::Cc;
                        self.selected_ids.clear();
                        self.detail = None;
                        self.filter = Filter::All;
                        self.item_search.clear();
                    }
                    let agy_active = self.tab == Tab::Agy;
                    if pill_tab(ui, "Antigravity", agy_active, pal).clicked() && !agy_active {
                        self.tab = Tab::Agy;
                        self.selected_ids.clear();
                        self.detail = None;
                        self.filter = Filter::All;
                        self.item_search.clear();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_label = if self.dark_mode { "☀ 浅色" } else { "☾ 深色" };
                        if ui.button(theme_label).clicked() {
                            self.dark_mode = !self.dark_mode;
                            apply_theme(ctx, self.dark_mode);
                        }
                        if self.tab == Tab::Cc
                            && ui
                                .add(
                                    egui::Button::new(RichText::new("一键优化全部").color(Color32::WHITE).strong())
                                        .fill(pal.accent)
                                        .stroke(Stroke::NONE)
                                        .rounding(6.0),
                                )
                                .clicked()
                        {
                            self.cc_auto_clean_all();
                        }
                        if ui.button("刷新").clicked() {
                            match self.tab {
                                Tab::Cc => {
                                    self.reload_cc_sessions();
                                    if let Some(p) = self.selected_cc_path.clone() {
                                        self.load_cc_messages(&p);
                                    }
                                }
                                Tab::Agy => {
                                    self.reload_agy_sessions();
                                    if let Some(id) = self.selected_agy_id.clone() {
                                        self.load_agy_steps(&id, self.agy_only_errors);
                                    }
                                }
                            }
                        }
                        ui.checkbox(&mut self.force, RichText::new("强制执行").color(pal.muted));
                    });
                });
            });

        egui::TopBottomPanel::bottom("status")
            .exact_height(30.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .inner_margin(egui::Margin::symmetric(16.0, 6.0)),
            )
            .show(ctx, |ui| {
                let col = if self.status_is_err { pal.danger } else { pal.muted };
                ui.label(RichText::new(&self.status_msg).color(col).size(12.0));
            });

        egui::SidePanel::left("sidebar")
            .default_width(330.0)
            .min_width(260.0)
            .max_width(480.0)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.session_search)
                        .hint_text("搜索项目名 / 会话标题 / ID...")
                        .margin(egui::Margin::symmetric(10.0, 7.0))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(10.0);
                let q = self.session_search.trim().to_lowercase();

                egui::ScrollArea::vertical().id_salt("sidebar_scroll").show(ui, |ui| {
                    match self.tab {
                        Tab::Cc => {
                            let mut groups: BTreeMap<String, Vec<CcSession>> = BTreeMap::new();
                            for s in &self.cc_sessions {
                                if !q.is_empty()
                                    && !s.title.to_lowercase().contains(&q)
                                    && !s.subtitle.to_lowercase().contains(&q)
                                    && !s.project.to_lowercase().contains(&q)
                                    && !s.id.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                groups.entry(s.project_label.clone()).or_default().push(s.clone());
                            }
                            let mut gvec: Vec<(String, Vec<CcSession>, u64)> = groups
                                .into_iter()
                                .map(|(k, v)| {
                                    let tot = v.iter().map(|x| x.size_bytes).sum();
                                    (k, v, tot)
                                })
                                .collect();
                            gvec.sort_by(|a, b| b.2.cmp(&a.2));

                            for (gname, items, total_b) in gvec {
                                let gkey = format!("cc:{gname}");
                                let collapsed = self.collapsed_groups.contains(&gkey);
                                let arrow = if collapsed { "▸" } else { "▾" };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(format!("{arrow}  {gname} ({})  ·  {}", items.len(), fmt_bytes(total_b)))
                                                .color(pal.muted)
                                                .size(11.5)
                                                .strong(),
                                        )
                                        .fill(pal.bg)
                                        .stroke(Stroke::NONE)
                                        .rounding(6.0),
                                    )
                                    .clicked()
                                {
                                    if collapsed {
                                        self.collapsed_groups.remove(&gkey);
                                    } else {
                                        self.collapsed_groups.insert(gkey);
                                    }
                                }
                                ui.add_space(4.0);
                                if !collapsed {
                                    for s in items {
                                        let active = self.selected_cc_path.as_deref() == Some(&s.path);
                                        let fill = if active { pal.selected_bg } else { pal.card };
                                        let stroke = if active {
                                            Stroke::new(1.5_f32, pal.accent)
                                        } else {
                                            Stroke::new(1.0_f32, pal.border)
                                        };
                                        let resp = egui::Frame::none()
                                            .fill(fill)
                                            .stroke(stroke)
                                            .rounding(8.0)
                                            .inner_margin(egui::Margin::same(10.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                let title = if s.title.is_empty() { &s.project_label } else { &s.title };
                                                ui.label(RichText::new(title).color(pal.text).strong().size(12.5));
                                                ui.add_space(3.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(RichText::new(fmt_bytes(s.size_bytes)).color(pal.accent).strong().size(11.0));
                                                    ui.label(RichText::new(format!("{} 行", s.lines)).color(pal.muted).size(11.0));
                                                    if s.busy {
                                                        ui.label(RichText::new("● 运行中").color(pal.warn).size(11.0));
                                                    }
                                                });
                                                if !s.subtitle.is_empty() {
                                                    ui.add_space(2.0);
                                                    ui.label(RichText::new(&s.subtitle).color(pal.muted).size(10.5));
                                                }
                                            })
                                            .response;
                                        if resp.interact(egui::Sense::click()).clicked() {
                                            self.load_cc_messages(&s.path);
                                        }
                                        ui.add_space(5.0);
                                    }
                                }
                                ui.add_space(8.0);
                            }
                        }
                        Tab::Agy => {
                            let mut groups: BTreeMap<String, Vec<AgySession>> = BTreeMap::new();
                            for s in &self.agy_sessions {
                                if !q.is_empty()
                                    && !s.title.to_lowercase().contains(&q)
                                    && !s.parent_title.to_lowercase().contains(&q)
                                    && !s.workspace.to_lowercase().contains(&q)
                                    && !s.id.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let k = if s.workspace.is_empty() {
                                    "未分组".to_string()
                                } else {
                                    s.workspace.clone()
                                };
                                groups.entry(k).or_default().push(s.clone());
                            }
                            let mut gvec: Vec<(String, Vec<AgySession>, u64, i64)> = groups
                                .into_iter()
                                .map(|(k, v)| {
                                    let tot = v.iter().map(|x| x.size_bytes).sum();
                                    let errs = v.iter().map(|x| x.errors).sum();
                                    (k, v, tot, errs)
                                })
                                .collect();
                            gvec.sort_by(|a, b| b.2.cmp(&a.2));

                            for (gname, items, total_b, total_errs) in gvec {
                                let gkey = format!("agy:{gname}");
                                let collapsed = self.collapsed_groups.contains(&gkey);
                                let arrow = if collapsed { "▸" } else { "▾" };
                                let err_tag = if total_errs > 0 { format!("  ·  {total_errs}错") } else { String::new() };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(format!("{arrow}  {gname} ({})  ·  {}{err_tag}", items.len(), fmt_bytes(total_b)))
                                                .color(pal.muted)
                                                .size(11.5)
                                                .strong(),
                                        )
                                        .fill(pal.bg)
                                        .stroke(Stroke::NONE)
                                        .rounding(6.0),
                                    )
                                    .clicked()
                                {
                                    if collapsed {
                                        self.collapsed_groups.remove(&gkey);
                                    } else {
                                        self.collapsed_groups.insert(gkey);
                                    }
                                }
                                ui.add_space(4.0);
                                if !collapsed {
                                    for s in items {
                                        let active = self.selected_agy_id.as_deref() == Some(&s.id);
                                        let is_sub = s.nesting_depth > 0 || !s.parent_id.is_empty();
                                        let display_title = if is_sub {
                                            format!(
                                                "↳ {}子代理",
                                                if s.agent_name.is_empty() {
                                                    String::new()
                                                } else {
                                                    format!("[{}] ", s.agent_name)
                                                }
                                            )
                                        } else if !s.title.is_empty() {
                                            s.title.clone()
                                        } else {
                                            s.id.chars().take(12).collect()
                                        };
                                        let fill = if active { pal.selected_bg } else { pal.card };
                                        let stroke = if active {
                                            Stroke::new(1.5_f32, pal.accent)
                                        } else if is_sub {
                                            Stroke::new(1.0_f32, pal.warn)
                                        } else {
                                            Stroke::new(1.0_f32, pal.border)
                                        };
                                        let indent = if is_sub { 14.0 } else { 0.0 };
                                        let resp = ui
                                            .horizontal(|ui| {
                                                ui.add_space(indent);
                                                egui::Frame::none()
                                                    .fill(fill)
                                                    .stroke(stroke)
                                                    .rounding(8.0)
                                                    .inner_margin(egui::Margin::same(10.0))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        ui.label(RichText::new(&display_title).color(pal.text).strong().size(12.5));
                                                        if is_sub {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "所属: {}",
                                                                    if s.parent_title.is_empty() {
                                                                        &s.parent_id
                                                                    } else {
                                                                        &s.parent_title
                                                                    }
                                                                ))
                                                                .color(pal.warn)
                                                                .size(11.0),
                                                            );
                                                        }
                                                        ui.add_space(3.0);
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(RichText::new(fmt_bytes(s.size_bytes)).color(pal.accent).strong().size(11.0));
                                                            ui.label(RichText::new(format!("{} 步", s.steps)).color(pal.muted).size(11.0));
                                                            if s.project_id == "default-cli-project" {
                                                                ui.label(RichText::new("CLI默认").color(pal.muted).size(10.5));
                                                            }
                                                            if s.errors > 0 {
                                                                ui.label(RichText::new(format!("{} 报错", s.errors)).color(pal.danger).strong().size(11.0));
                                                            }
                                                            if s.scratch_bytes > 10 * 1024 * 1024 {
                                                                ui.label(RichText::new(format!("临时 {}", fmt_bytes(s.scratch_bytes))).color(pal.warn).size(11.0));
                                                            }
                                                            if s.wal_active {
                                                                ui.label(RichText::new("WAL活跃").color(pal.warn).size(11.0));
                                                            }
                                                        });
                                                    })
                                                    .response
                                            })
                                            .inner;
                                        if resp.interact(egui::Sense::click()).clicked() {
                                            self.load_agy_steps(&s.id, self.agy_only_errors);
                                        }
                                        ui.add_space(5.0);
                                    }
                                }
                                ui.add_space(8.0);
                            }
                        }
                    }
                });
            });

        if self.detail.is_some() {
            egui::SidePanel::right("detail_viewer")
                .default_width(430.0)
                .min_width(300.0)
                .max_width(720.0)
                .frame(
                    egui::Frame::none()
                        .fill(pal.panel)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .inner_margin(egui::Margin::same(14.0)),
                )
                .show(ctx, |ui| {
                    let mut close = false;
                    let mut del_one = false;
                    let mut toggle_sel = false;
                    if let Some(ref d) = self.detail {
                        let is_sel = self.selected_ids.contains(&d.id);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&d.title).color(pal.text).strong().size(14.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("✕").clicked() {
                                    close = true;
                                }
                                if ui.button(RichText::new("删除此条").color(pal.danger).strong()).clicked() {
                                    del_one = true;
                                }
                                if ui.button(if is_sel { "取消选中" } else { "勾选此条" }).clicked() {
                                    toggle_sel = true;
                                }
                            });
                        });
                        ui.label(RichText::new(&d.meta).color(pal.muted).size(11.0));
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().id_salt("detail_scroll").show(ui, |ui| {
                            for sec in &d.sections {
                                let border_col = if sec.is_error { pal.danger } else { pal.border };
                                let fill_col = if sec.is_error { pal.err_bg } else { pal.bg };
                                egui::Frame::none()
                                    .fill(fill_col)
                                    .stroke(Stroke::new(1.0_f32, border_col))
                                    .rounding(8.0)
                                    .inner_margin(egui::Margin::same(10.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(RichText::new(&sec.label).strong().color(if sec.is_error { pal.danger } else { pal.accent }).size(11.5));
                                        ui.add_space(6.0);
                                        let mut text_clone = sec.text.clone();
                                        ui.add(
                                            egui::TextEdit::multiline(&mut text_clone)
                                                .desired_width(f32::INFINITY)
                                                .frame(false)
                                                .text_color(pal.text)
                                                .font(egui::TextStyle::Monospace)
                                                .interactive(true),
                                        );
                                    });
                                ui.add_space(10.0);
                            }
                        });
                    }
                    if toggle_sel {
                        if let Some(ref d) = self.detail {
                            if self.selected_ids.contains(&d.id) {
                                self.selected_ids.remove(&d.id);
                            } else {
                                self.selected_ids.insert(d.id.clone());
                            }
                        }
                    }
                    if del_one {
                        if let Some(d) = self.detail.take() {
                            self.selected_ids.clear();
                            self.selected_ids.insert(d.id);
                            self.delete_selected();
                        }
                    }
                    if close {
                        self.detail = None;
                    }
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg).inner_margin(egui::Margin::same(16.0)))
            .show(ctx, |ui| match self.tab {
                Tab::Cc => self.render_cc_center(ui, pal),
                Tab::Agy => self.render_agy_center(ui, pal),
            });
    }
}

impl App {
    fn render_cc_center(&mut self, ui: &mut egui::Ui, pal: Palette) {
        if self.selected_cc_path.is_none() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("请在左侧选择一个 Claude Code 会话").color(pal.muted).size(14.5));
            });
            return;
        }
        let err_cnt = self.cc_items.iter().filter(|i| i.is_error || i.is_refusal).count();
        ui.horizontal(|ui| {
            stat_card(ui, "文件体积", &fmt_bytes(self.cc_size_bytes), pal.text, pal);
            stat_card(ui, "总行数 / 活跃节点", &format!("{} / {}", self.cc_total_lines, self.cc_active_count), pal.text, pal);
            stat_card(ui, "当前活跃 Tokens", &format!("{}", self.cc_active_tokens), pal.accent, pal);
            stat_card(ui, "报错 / 拒答", &format!("{err_cnt}"), if err_cnt > 0 { pal.danger } else { pal.ok }, pal);
        });
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("一键自动优化").color(Color32::WHITE).strong())
                        .fill(pal.accent)
                        .stroke(Stroke::NONE)
                        .rounding(6.0),
                )
                .clicked()
            {
                self.cc_auto_clean(false);
            }
            if ui.button("预览效果").clicked() {
                self.cc_auto_clean(true);
            }
            ui.checkbox(&mut self.cc_keep_thinking, "保留 Thinking");
            ui.checkbox(&mut self.cc_keep_images, "保留图片");
            if !self.cc_projects.is_empty() {
                ui.separator();
                let cur_label = self.cc_projects.get(self.cc_move_idx).map(|p| p.1.as_str()).unwrap_or("");
                egui::ComboBox::from_id_salt("cc_move_combo")
                    .selected_text(cur_label)
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        for (i, (_, cwd)) in self.cc_projects.iter().enumerate() {
                            ui.selectable_value(&mut self.cc_move_idx, i, cwd);
                        }
                    });
                if ui.button("移动到项目").clicked() {
                    if let (Some(src), Some((tdir, tcwd))) = (
                        self.selected_cc_path.clone(),
                        self.cc_projects.get(self.cc_move_idx).cloned(),
                    ) {
                        match cc::move_session_to_project(&PathBuf::from(&src), &tdir, &tcwd, self.force) {
                            Ok(np) => {
                                let ns = np.to_string_lossy().to_string();
                                self.set_ok(format!("已移动到 {tcwd}"));
                                self.reload_cc_sessions();
                                self.load_cc_messages(&ns);
                            }
                            Err(e) => self.set_err(format!("移动失败: {e:#}")),
                        }
                    }
                }
            }
        });
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.item_search).hint_text("筛选消息...").desired_width(180.0));
            ui.selectable_value(&mut self.filter, Filter::All, "全部");
            ui.selectable_value(&mut self.filter, Filter::Errors, "报错/拒答");
            ui.selectable_value(&mut self.filter, Filter::Noise, "噪音/大图");
            if ui.button("选中报错/拒答").clicked() {
                for it in &self.cc_items {
                    if it.is_error || it.is_refusal {
                        self.selected_ids.insert(it.uuid.clone());
                    }
                }
            }
            let sel_n = self.selected_ids.len();
            if ui
                .add_enabled(sel_n > 0, egui::Button::new(RichText::new(format!("删除选中 ({sel_n})")).color(pal.danger).strong()))
                .clicked()
            {
                self.delete_selected();
            }
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        let q = self.item_search.trim().to_lowercase();
        let filtered: Vec<CcItem> = self
            .cc_items
            .iter()
            .filter(|it| match self.filter {
                Filter::All => true,
                Filter::Errors => it.is_error || it.is_refusal,
                Filter::Noise => {
                    it.is_thinking_only
                        || it.has_image
                        || it.kind.starts_with("attachment")
                        || it.kind == "local_cmd"
                        || it.kind.starts_with("system:")
                }
            })
            .filter(|it| q.is_empty() || it.preview.to_lowercase().contains(&q) || it.kind.to_lowercase().contains(&q))
            .cloned()
            .collect();

        let mut click_uuid: Option<String> = None;
        egui::ScrollArea::vertical().id_salt("cc_items_scroll").show(ui, |ui| {
            for it in filtered {
                let mut checked = self.selected_ids.contains(&it.uuid);
                let viewing = self.detail.as_ref().map(|d| d.id == it.uuid).unwrap_or(false);
                let bg = if viewing {
                    pal.view_bg
                } else if checked {
                    pal.selected_bg
                } else if it.is_error || it.is_refusal {
                    pal.err_bg
                } else {
                    pal.card
                };
                let stroke = if viewing {
                    Stroke::new(1.2_f32, pal.ok)
                } else if checked {
                    Stroke::new(1.2_f32, pal.accent)
                } else if it.is_error || it.is_refusal {
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 38, 38, 80))
                } else {
                    Stroke::new(1.0_f32, pal.border)
                };
                egui::Frame::none()
                    .fill(bg)
                    .stroke(stroke)
                    .rounding(6.0)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    self.selected_ids.insert(it.uuid.clone());
                                } else {
                                    self.selected_ids.remove(&it.uuid);
                                }
                            }
                            ui.label(RichText::new(format!("#{}", it.pos)).color(pal.muted).monospace().size(11.0));
                            let kcol = if it.is_error || it.is_refusal {
                                pal.danger
                            } else if it.kind == "user" {
                                pal.accent
                            } else {
                                pal.text
                            };
                            ui.label(RichText::new(&it.kind).color(kcol).strong().size(11.5));
                            ui.label(RichText::new(fmt_bytes(it.bytes)).color(pal.muted).size(11.0));
                            if ui
                                .add(egui::Label::new(RichText::new(if it.preview.is_empty() { "(空)" } else { &it.preview }).color(pal.text).size(11.5)).sense(egui::Sense::click()).truncate())
                                .clicked()
                            {
                                click_uuid = Some(it.uuid.clone());
                            }
                        });
                    });
                ui.add_space(4.0);
            }
        });
        if let Some(u) = click_uuid {
            self.open_cc_detail(&u);
        }
    }

    fn render_agy_center(&mut self, ui: &mut egui::Ui, pal: Palette) {
        if self.selected_agy_id.is_none() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("请在左侧选择一个 Antigravity 会话").color(pal.muted).size(14.5));
            });
            return;
        }
        ui.horizontal(|ui| {
            stat_card(ui, "DB 体积", &fmt_bytes(self.agy_size_bytes), pal.text, pal);
            stat_card(ui, "总步骤 / 轮次", &format!("{} / {}", self.agy_total_steps, self.agy_turns_count), pal.text, pal);
            stat_card(ui, "报错 / 安全拦截", &format!("{}", self.agy_total_errors), if self.agy_total_errors > 0 { pal.danger } else { pal.ok }, pal);
            stat_card(ui, "Scratch 临时空间", &fmt_bytes(self.agy_scratch_bytes), pal.warn, pal);
        });
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.agy_total_errors > 0,
                    egui::Button::new(RichText::new(format!("一键删除报错 ({})", self.agy_total_errors)).color(Color32::WHITE).strong())
                        .fill(if self.agy_total_errors > 0 { pal.accent } else { pal.border })
                        .stroke(Stroke::NONE)
                        .rounding(6.0),
                )
                .clicked()
            {
                if let Some(id) = self.selected_agy_id.clone() {
                    match agy::prune_conversation(PruneArgs {
                        id: id.clone(),
                        drop_errors: true,
                        drop_steps: None,
                        dry_run: false,
                        force: self.force,
                        no_backup: false,
                    }) {
                        Ok(()) => {
                            self.set_ok("已一键删除报错步骤并重编全套索引");
                            self.reload_agy_sessions();
                            self.load_agy_steps(&id, self.agy_only_errors);
                        }
                        Err(e) => self.set_err(format!("优化失败: {e:#}")),
                    }
                }
            }
            if ui.button("尾部回滚 1 轮").clicked() {
                if let Some(id) = self.selected_agy_id.clone() {
                    match agy::rollback_conversation(RollbackArgs {
                        id: id.clone(),
                        to_step: None,
                        drop_last_turns: Some(1),
                        dry_run: false,
                        force: self.force,
                        no_backup: false,
                    }) {
                        Ok(()) => {
                            self.set_ok("已回滚最后 1 轮执行");
                            self.reload_agy_sessions();
                            self.load_agy_steps(&id, self.agy_only_errors);
                        }
                        Err(e) => self.set_err(format!("回滚失败: {e:#}")),
                    }
                }
            }
            if ui.add_enabled(self.agy_scratch_bytes > 0, egui::Button::new("清理 Scratch")).clicked() {
                if let Some(id) = self.selected_agy_id.clone() {
                    match agy::clean_scratch(&id) {
                        Ok(freed) => {
                            self.set_ok(format!("已释放 Scratch 空间 {}", fmt_bytes(freed)));
                            self.reload_agy_sessions();
                            self.agy_scratch_bytes = 0;
                        }
                        Err(e) => self.set_err(format!("清理失败: {e:#}")),
                    }
                }
            }
            if !self.agy_projects.is_empty() {
                ui.separator();
                let cur_label = self.agy_projects.get(self.agy_move_idx).map(|p| p.label.as_str()).unwrap_or("");
                egui::ComboBox::from_id_salt("agy_move_combo")
                    .selected_text(cur_label)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for (i, p) in self.agy_projects.iter().enumerate() {
                            ui.selectable_value(&mut self.agy_move_idx, i, &p.label);
                        }
                    });
                if ui.button("移动到项目").clicked() {
                    if let (Some(id), Some(tp)) = (
                        self.selected_agy_id.clone(),
                        self.agy_projects.get(self.agy_move_idx).cloned(),
                    ) {
                        match agy::move_session_to_project(&id, &tp.project_id, &tp.workspace_uri, self.force) {
                            Ok(_) => {
                                self.set_ok(format!("已归属到 {}！重启 Antigravity 生效", tp.label));
                                self.reload_agy_sessions();
                            }
                            Err(e) => self.set_err(format!("移动失败: {e:#}")),
                        }
                    }
                }
            }
        });
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.item_search).hint_text("筛选 step / 内容...").desired_width(180.0));
            if ui.selectable_label(!self.agy_only_errors, "最近 500 步").clicked() && self.agy_only_errors {
                if let Some(id) = self.selected_agy_id.clone() {
                    self.load_agy_steps(&id, false);
                }
            }
            if ui.selectable_label(self.agy_only_errors, "仅看报错").clicked() && !self.agy_only_errors {
                if let Some(id) = self.selected_agy_id.clone() {
                    self.load_agy_steps(&id, true);
                }
            }
            if ui.button("选中当前报错").clicked() {
                for st in &self.agy_steps {
                    if st.is_error {
                        self.selected_ids.insert(st.idx.to_string());
                    }
                }
            }
            let sel_n = self.selected_ids.len();
            if ui
                .add_enabled(sel_n > 0, egui::Button::new(RichText::new(format!("删除选中 ({sel_n})")).color(pal.danger).strong()))
                .clicked()
            {
                self.delete_selected();
            }
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        let q = self.item_search.trim().to_lowercase();
        let filtered: Vec<AgyStep> = self
            .agy_steps
            .iter()
            .filter(|st| {
                q.is_empty()
                    || st.preview.to_lowercase().contains(&q)
                    || st.type_name.to_lowercase().contains(&q)
                    || st.idx.to_string().contains(&q)
            })
            .cloned()
            .collect();

        let mut click_idx: Option<i64> = None;
        egui::ScrollArea::vertical().id_salt("agy_steps_scroll").show(ui, |ui| {
            for st in filtered {
                let key = st.idx.to_string();
                let mut checked = self.selected_ids.contains(&key);
                let viewing = self.detail.as_ref().map(|d| d.id == key).unwrap_or(false);
                let bg = if viewing {
                    pal.view_bg
                } else if checked {
                    pal.selected_bg
                } else if st.is_error {
                    pal.err_bg
                } else {
                    pal.card
                };
                let stroke = if viewing {
                    Stroke::new(1.2_f32, pal.ok)
                } else if checked {
                    Stroke::new(1.2_f32, pal.accent)
                } else if st.is_error {
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 38, 38, 80))
                } else {
                    Stroke::new(1.0_f32, pal.border)
                };
                egui::Frame::none()
                    .fill(bg)
                    .stroke(stroke)
                    .rounding(6.0)
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    self.selected_ids.insert(key.clone());
                                } else {
                                    self.selected_ids.remove(&key);
                                }
                            }
                            ui.label(RichText::new(format!("{:>5}", st.idx)).color(pal.muted).monospace().size(11.0));
                            let tcol = if st.is_error {
                                pal.danger
                            } else if st.step_type == 14 {
                                pal.accent
                            } else if st.step_type == 23 {
                                pal.warn
                            } else {
                                pal.text
                            };
                            ui.label(RichText::new(&st.type_name).color(tcol).strong().size(11.5));
                            ui.label(RichText::new(fmt_bytes(st.bytes)).color(pal.muted).size(11.0));
                            if ui
                                .add(egui::Label::new(RichText::new(if st.preview.is_empty() { "(无文本摘要)" } else { &st.preview }).color(pal.text).size(11.5)).sense(egui::Sense::click()).truncate())
                                .clicked()
                            {
                                click_idx = Some(st.idx);
                            }
                        });
                    });
                ui.add_space(4.0);
            }
        });
        if let Some(i) = click_idx {
            self.open_agy_detail(i);
        }
    }
}

fn pill_tab(ui: &mut egui::Ui, label: &str, active: bool, pal: Palette) -> egui::Response {
    let fill = if active { pal.accent_soft } else { Color32::TRANSPARENT };
    let text_col = if active { pal.accent } else { pal.muted };
    let stroke = if active {
        Stroke::new(1.0_f32, pal.accent)
    } else {
        Stroke::NONE
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(text_col).strong().size(13.0))
            .fill(fill)
            .stroke(stroke)
            .rounding(7.0),
    )
}

fn stat_card(ui: &mut egui::Ui, label: &str, value: &str, val_color: Color32, pal: Palette) {
    egui::Frame::none()
        .fill(pal.card)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(8.0)
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_min_width(140.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(label).color(pal.muted).size(11.0));
                ui.add_space(2.0);
                ui.label(RichText::new(value).color(val_color).strong().size(16.0));
            });
        });
}

fn parse_sections(val: &Value) -> Vec<DetailSection> {
    val.as_array()
        .map(|arr| {
            arr.iter()
                .map(|s| DetailSection {
                    label: s["label"].as_str().unwrap_or("").to_string(),
                    text: s["text"].as_str().unwrap_or("").to_string(),
                    is_error: s["is_error"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn install_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ]
    } else if cfg!(target_os = "windows") {
        &[
            "C:\\Windows\\Fonts\\msyh.ttc",
            "C:\\Windows\\Fonts\\msyhbd.ttc",
            "C:\\Windows\\Fonts\\simhei.ttf",
            "C:\\Windows\\Fonts\\simsun.ttc",
        ]
    } else {
        &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        ]
    };
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts.font_data.insert("cjk".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    let pal = if dark { dark_palette() } else { light_palette() };
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_fill = pal.bg;
    visuals.panel_fill = pal.panel;
    visuals.extreme_bg_color = pal.bg;
    visuals.widgets.noninteractive.bg_fill = pal.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.bg_fill = pal.card;
    visuals.widgets.inactive.weak_bg_fill = pal.card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.rounding = egui::Rounding::same(6.0_f32);
    visuals.widgets.hovered.bg_fill = pal.card_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.hovered.rounding = egui::Rounding::same(6.0_f32);
    visuals.widgets.active.bg_fill = pal.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.active.rounding = egui::Rounding::same(6.0_f32);
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    ctx.set_style(style);
}

pub fn launch() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SessionSlim · 会话精简与抢救工具")
            .with_inner_size(Vec2::new(1280.0, 800.0))
            .with_min_inner_size(Vec2::new(900.0, 560.0)),
        ..Default::default()
    };
    eframe::run_native(
        "SessionSlim",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {e}"))
}

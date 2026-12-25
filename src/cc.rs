use anyhow::{bail, Context, Result};
use chrono::Local;
use clap::{Args, Subcommand};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Subcommand, Debug)]
pub enum CcCmd {
    /// List Claude Code sessions with size and active token estimates
    List {
        /// Optional project name filter
        filter: Option<String>,
    },
    /// Clean & compact a Claude Code session (or --all above threshold)
    Clean(CcCleanArgs),
}

#[derive(Args, Debug)]
pub struct CcCleanArgs {
    /// Project name substring, session UUID, or direct .jsonl path
    pub target: Option<String>,
    /// Scan all projects under ~/.claude/projects/
    #[arg(long)]
    pub all: bool,
    /// Only clean sessions >= this size in MB when using --all (default: 3.0)
    #[arg(long, default_value_t = 3.0)]
    pub min_mb: f64,
    /// Preview changes without modifying any files
    #[arg(long)]
    pub dry_run: bool,
    /// Keep historical thinking blocks
    #[arg(long)]
    pub keep_thinking: bool,
    /// Keep base64 image blocks in tool results
    #[arg(long)]
    pub keep_images: bool,
    /// Trim tool_result text longer than N chars (0 = disable)
    #[arg(long, default_value_t = 1800)]
    pub max_tool_chars: usize,
    /// Proceed even if a running claude process has the project open
    #[arg(long)]
    pub force: bool,
    /// Do not create a .bak backup file
    #[arg(long)]
    pub no_backup: bool,
}

pub fn run(cmd: CcCmd) -> Result<()> {
    match cmd {
        CcCmd::List { filter } => list_sessions(filter.as_deref()),
        CcCmd::Clean(args) => clean_sessions(args),
    }
}

pub fn claude_projects_dir() -> Result<PathBuf> {
    let home = crate::platform::home_dir()?;
    Ok(home.join(".claude").join("projects"))
}

pub fn discover_jsonl_files() -> Result<Vec<(String, PathBuf)>> {
    let root = claude_projects_dir()?;
    if !root.exists() {
        bail!("Claude projects directory not found: {}", root.display());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let proj = entry.file_name().to_string_lossy().to_string();
        for sub in fs::read_dir(&p)? {
            let sub = sub?;
            let sp = sub.path();
            if sp.is_file() && sp.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                out.push((proj.clone(), sp));
            }
        }
    }
    out.sort_by_key(|(_, p)| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
    out.reverse();
    Ok(out)
}

fn list_sessions(filter: Option<&str>) -> Result<()> {
    let files = discover_jsonl_files()?;
    println!("{:<34} {:<38} {:>9} {:>8}", "PROJECT", "SESSION", "SIZE", "LINES");
    println!("{}", "-".repeat(94));
    for (proj, path) in files {
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if let Some(f) = filter {
            let fl = f.to_lowercase();
            if !proj.to_lowercase().contains(&fl) && !name.to_lowercase().contains(&fl) {
                continue;
            }
        }
        let size = fs::metadata(&path)?.len();
        let lines = count_lines(&path).unwrap_or(0);
        let proj_short: String = proj.chars().take(33).collect();
        println!(
            "{:<34} {:<38} {:>7.2}MB {:>8}",
            proj_short,
            name,
            size as f64 / (1024.0 * 1024.0),
            lines
        );
    }
    Ok(())
}

pub fn count_lines(path: &Path) -> Result<usize> {
    let f = File::open(path)?;
    let r = BufReader::new(f);
    Ok(r.lines().count())
}

pub struct SessionMeta {
    pub lines: usize,
    pub title: String,
    pub subtitle: String,
}

/// Fast single-pass scan to extract line count and human-readable session title.
pub fn extract_session_meta(path: &Path) -> Result<SessionMeta> {
    let f = File::open(path)?;
    let r = BufReader::new(f);
    let mut lines = 0usize;
    let mut ai_title: Option<String> = None;
    let mut last_prompt: Option<String> = None;
    let mut first_user: Option<String> = None;
    for line in r.lines() {
        let line = line?;
        lines += 1;
        // Fast string pre-filter to avoid JSON-parsing huge tool_result lines
        if line.contains("\"ai-title\"") || line.contains("\"last-prompt\"") {
            if let Ok(o) = serde_json::from_str::<Value>(&line) {
                match o.get("type").and_then(|v| v.as_str()) {
                    Some("ai-title") => {
                        if let Some(s) = o.get("aiTitle").and_then(|v| v.as_str()) {
                            let t = s.trim();
                            if !t.is_empty() {
                                ai_title = Some(t.to_string());
                            }
                        }
                    }
                    Some("last-prompt") => {
                        if let Some(s) = o.get("lastPrompt").and_then(|v| v.as_str()) {
                            let t = s.trim();
                            if !t.is_empty() {
                                last_prompt = Some(t.chars().take(60).collect());
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else if first_user.is_none() && line.contains("\"type\":\"user\"") && line.len() < 4000 {
            if let Ok(o) = serde_json::from_str::<Value>(&line) {
                if o.get("type").and_then(|v| v.as_str()) == Some("user")
                    && o.get("isMeta").and_then(|v| v.as_bool()) != Some(true)
                    && o.get("isCompactSummary").and_then(|v| v.as_bool()) != Some(true)
                {
                    if let Some(s) = o.pointer("/message/content").and_then(|v| v.as_str()) {
                        let t = s.trim();
                        if !t.is_empty() && !t.starts_with('<') {
                            first_user = Some(t.replace('\n', " ").chars().take(60).collect());
                        }
                    }
                }
            }
        }
    }
    let title = ai_title
        .clone()
        .or_else(|| first_user.clone())
        .or_else(|| last_prompt.clone())
        .unwrap_or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .chars()
                .take(8)
                .collect()
        });
    let subtitle = if ai_title.is_some() {
        last_prompt.unwrap_or_default()
    } else {
        last_prompt
            .filter(|lp| lp != &title)
            .unwrap_or_default()
    };
    Ok(SessionMeta {
        lines,
        title,
        subtitle,
    })
}

/// List available Claude Code project directories with their decoded cwd path.
pub fn list_projects() -> Result<Vec<(String, String)>> {
    let root = claude_projects_dir()?;
    let mut out = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let enc = entry.file_name().to_string_lossy().to_string();
        let mut cwd = String::new();
        if let Ok(rd) = fs::read_dir(&p) {
            'outer: for sub in rd.flatten() {
                let sp = sub.path();
                if sp.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                    if let Ok(f) = File::open(&sp) {
                        for line in BufReader::new(f).lines().take(200).flatten() {
                            if line.contains("\"cwd\"") {
                                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                                    if let Some(c) = v.get("cwd").and_then(|x| x.as_str()) {
                                        let c_enc = crate::platform::encode_cc_project_dir(c);
                                        if c_enc == enc {
                                            cwd = c.to_string();
                                            break 'outer;
                                        }
                                        // Trim trailing sub-directory segments when cwd is inside a subdir of project root
                                        let mut cur = PathBuf::from(c);
                                        while let Some(parent) = cur.parent() {
                                            let ps = parent.to_string_lossy().to_string();
                                            if crate::platform::encode_cc_project_dir(&ps) == enc {
                                                cwd = ps;
                                                break 'outer;
                                            }
                                            if ps.len() <= 1 {
                                                break;
                                            }
                                            cur = parent.to_path_buf();
                                        }
                                        if cwd.is_empty() {
                                            cwd = c.to_string();
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if cwd.is_empty() {
            cwd = enc.replacen('-', "/", 1).replace('-', "/");
        }
        out.push((enc, cwd));
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(out)
}

/// Move a Claude Code session (.jsonl + optional companion dir) to another project and update cwd fields.
pub fn move_session_to_project(src_path: &Path, target_dir_name: &str, target_cwd: &str, force: bool) -> Result<PathBuf> {
    let src_proj = src_path
        .parent()
        .and_then(|d| d.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if src_proj == target_dir_name {
        bail!("会话已经在该项目中");
    }
    if !force {
        let active = active_claude_cwds();
        if let Some(cwd) = is_project_busy(&src_proj, &active) {
            bail!("Claude Code 正在 {cwd} 中运行，请先退出或勾选「强制执行」");
        }
    }
    let root = claude_projects_dir()?;
    let dst_dir = root.join(target_dir_name);
    fs::create_dir_all(&dst_dir)?;
    let fname = src_path.file_name().context("invalid src filename")?;
    let dst_path = dst_dir.join(fname);
    if dst_path.exists() {
        bail!("目标项目已存在同名会话文件: {}", dst_path.display());
    }

    // Rewrite cwd field in every JSON line to tmp file inside dst_dir
    let tmp_path = dst_path.with_extension("jsonl.tmp");
    {
        let reader = BufReader::new(File::open(src_path)?);
        let mut writer = BufWriter::new(File::create(&tmp_path)?);
        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if line.contains("\"cwd\"") {
                if let Ok(mut obj) = serde_json::from_str::<Value>(&line) {
                    if obj.get("cwd").is_some() {
                        obj["cwd"] = Value::String(target_cwd.to_string());
                    }
                    serde_json::to_writer(&mut writer, &obj)?;
                    writer.write_all(b"\n")?;
                    continue;
                }
            }
            writer.write_all(line.as_bytes())?;
            writer.write_all(b"\n")?;
        }
        writer.flush()?;
    }

    // Backup original before removing
    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let bak_path = src_path.with_file_name(format!("{}.bak.move.{}", fname.to_string_lossy(), ts));
    fs::copy(src_path, &bak_path)?;
    fs::rename(&tmp_path, &dst_path)?;
    fs::remove_file(src_path)?;

    // Move companion directory (<session-id>/) if present
    if let Some(stem) = src_path.file_stem() {
        let src_comp = src_path.parent().unwrap().join(stem);
        if src_comp.is_dir() {
            let dst_comp = dst_dir.join(stem);
            if !dst_comp.exists() {
                fs::rename(&src_comp, &dst_comp)?;
            }
        }
    }
    Ok(dst_path)
}

pub fn active_claude_cwds() -> Vec<String> {
    #[cfg(unix)]
    {
        let out = Command::new("sh")
            .arg("-c")
            .arg("pgrep -f 'claude' | xargs -I{} lsof -a -p {} -d cwd -Fn 2>/dev/null | grep '^n' | cut -c2-")
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            Err(_) => Vec::new(),
        }
    }
    #[cfg(not(unix))]
    {
        Vec::new()
    }
}

pub fn is_project_busy(proj_dir_name: &str, active_cwds: &[String]) -> Option<String> {
    // Claude encodes /Users/foo/bar as -Users-foo-bar
    for cwd in active_cwds {
        let encoded = crate::platform::encode_cc_project_dir(cwd);
        if encoded == proj_dir_name || proj_dir_name.ends_with(&encoded) {
            return Some(cwd.clone());
        }
    }
    None
}

fn clean_sessions(args: CcCleanArgs) -> Result<()> {
    if !args.all && args.target.is_none() {
        bail!("Provide a <target> (project name, UUID, or .jsonl path) or pass --all");
    }
    let active_cwds = if args.force || args.dry_run {
        Vec::new()
    } else {
        active_claude_cwds()
    };

    let targets: Vec<(String, PathBuf)> = if let Some(ref t) = args.target {
        let p = PathBuf::from(t);
        if p.exists() && p.is_file() {
            let proj = p
                .parent()
                .and_then(|d| d.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            vec![(proj, p)]
        } else {
            let tl = t.to_lowercase();
            discover_jsonl_files()?
                .into_iter()
                .filter(|(proj, path)| {
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    proj.to_lowercase().contains(&tl) || stem.to_lowercase().contains(&tl)
                })
                .collect()
        }
    } else {
        let min_bytes = (args.min_mb * 1024.0 * 1024.0) as u64;
        discover_jsonl_files()?
            .into_iter()
            .filter(|(_, p)| fs::metadata(p).map(|m| m.len() >= min_bytes).unwrap_or(false))
            .collect()
    };

    if targets.is_empty() {
        println!("No matching Claude Code sessions found.");
        return Ok(());
    }

    for (proj, path) in targets {
        if !args.force && !args.dry_run {
            if let Some(cwd) = is_project_busy(&proj, &active_cwds) {
                println!(
                    "[SKIP] {} (claude is currently running in {}; use --force to override)",
                    path.display(),
                    cwd
                );
                continue;
            }
        }
        match clean_one_file(&path, &args) {
            Ok(_) => {}
            Err(e) => eprintln!("[ERR] {}: {e:#}", path.display()),
        }
    }
    Ok(())
}

#[derive(Default, Debug, Clone)]
pub struct CleanStats {
    pub orig_lines: usize,
    pub orig_bytes: u64,
    pub new_lines: usize,
    pub new_bytes: u64,
    pub orig_tokens_est: usize,
    pub new_tokens_est: usize,
    pub dropped_err_or_refusal: usize,
    pub dropped_err_tools: usize,
    pub dropped_attachments: usize,
    pub dropped_local_cmd: usize,
    pub dropped_sys_noise: usize,
    pub dropped_thinking: usize,
    pub omitted_images: usize,
    pub trimmed_tool_results: usize,
    pub merged_assistant: usize,
}

pub fn clean_one_file(path: &Path, args: &CcCleanArgs) -> Result<CleanStats> {
    let orig_bytes = fs::metadata(path)?.len();
    let f = File::open(path)?;
    let reader = BufReader::new(f);

    let mut all_objs: Vec<Value> = Vec::new();
    let mut by_uuid: HashMap<String, usize> = HashMap::new();
    for (i, line) in reader.lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let mut obj: Value = serde_json::from_str(&line)
            .with_context(|| format!("JSON parse error at line {}", i + 1))?;
        if let Some(u) = obj.get("uuid").and_then(|v| v.as_str()) {
            by_uuid.insert(u.to_string(), all_objs.len());
        }
        obj["_line"] = json!(all_objs.len());
        all_objs.push(obj);
    }

    if all_objs.is_empty() {
        eprintln!("[SKIP] {} is empty", path.display());
        return Ok(CleanStats::default());
    }

    let last_uuid_idx = all_objs
        .iter()
        .rposition(|o| o.get("uuid").and_then(|v| v.as_str()).is_some())
        .context("No record with uuid found")?;

    // Walk back parentUuid to root (None, e.g., latest compact_boundary or first record)
    let mut chain_indices = Vec::new();
    let mut seen_uuids = HashSet::new();
    let mut cur_idx = Some(last_uuid_idx);
    while let Some(idx) = cur_idx {
        let u = all_objs[idx]["uuid"].as_str().unwrap().to_string();
        if !seen_uuids.insert(u) {
            bail!("Cycle detected in parentUuid chain");
        }
        chain_indices.push(idx);
        let pu = all_objs[idx].get("parentUuid").and_then(|v| v.as_str());
        cur_idx = pu.and_then(|p| by_uuid.get(p).copied());
    }
    chain_indices.reverse();
    let root_line = chain_indices[0];

    // Index parallel-sibling tool_results after root_line
    let mut tr_by_tid: HashMap<String, usize> = HashMap::new();
    for idx in root_line..all_objs.len() {
        let o = &all_objs[idx];
        if o.get("type").and_then(|v| v.as_str()) == Some("user") && o.get("uuid").is_some() {
            if let Some(arr) = o.pointer("/message/content").and_then(|v| v.as_array()) {
                for b in arr {
                    if b.get("type").and_then(|v| v.as_str()) == Some("tool_result") {
                        if let Some(tid) = b.get("tool_use_id").and_then(|v| v.as_str()) {
                            tr_by_tid.insert(tid.to_string(), idx);
                        }
                    }
                }
            }
        }
    }

    // Pull missing parallel tool_results into chain
    let mut expanded_indices = Vec::with_capacity(chain_indices.len());
    for (pos, &idx) in chain_indices.iter().enumerate() {
        expanded_indices.push(idx);
        let o = &all_objs[idx];
        if o.get("type").and_then(|v| v.as_str()) == Some("assistant") {
            let mid = o.pointer("/message/id").and_then(|v| v.as_str());
            let is_last_of_mid = pos + 1 >= chain_indices.len() || {
                let nxt = &all_objs[chain_indices[pos + 1]];
                nxt.get("type").and_then(|v| v.as_str()) != Some("assistant")
                    || nxt.pointer("/message/id").and_then(|v| v.as_str()) != mid
            };
            if is_last_of_mid {
                let mut tids = Vec::new();
                let mut k = pos as isize;
                while k >= 0 {
                    let ko = &all_objs[chain_indices[k as usize]];
                    if ko.get("type").and_then(|v| v.as_str()) != Some("assistant")
                        || ko.pointer("/message/id").and_then(|v| v.as_str()) != mid
                    {
                        break;
                    }
                    if let Some(arr) = ko.pointer("/message/content").and_then(|v| v.as_array()) {
                        for b in arr {
                            if b.get("type").and_then(|v| v.as_str()) == Some("tool_use") {
                                if let Some(id) = b.get("id").and_then(|v| v.as_str()) {
                                    tids.push(id.to_string());
                                }
                            }
                        }
                    }
                    k -= 1;
                }
                for tid in tids {
                    if let Some(&tr_idx) = tr_by_tid.get(&tid) {
                        let tr_uuid = all_objs[tr_idx]["uuid"].as_str().unwrap().to_string();
                        if seen_uuids.insert(tr_uuid) {
                            expanded_indices.push(tr_idx);
                        }
                    }
                }
            }
        }
    }

    // Collect tail non-uuid metadata records
    let mut tail_meta: BTreeMap<String, Value> = BTreeMap::new();
    for o in &all_objs[root_line..] {
        if o.get("uuid").is_none() {
            if let Some(t) = o.get("type").and_then(|v| v.as_str()) {
                if matches!(t, "mode" | "permission-mode" | "ai-title" | "last-prompt") {
                    let mut clean = o.clone();
                    clean.as_object_mut().map(|m| m.remove("_line"));
                    tail_meta.insert(t.to_string(), clean);
                }
            }
        }
    }

    // Identify failed tool_use_ids
    let mut err_tool_ids: HashSet<String> = HashSet::new();
    for &idx in &expanded_indices {
        let o = &all_objs[idx];
        if o.get("type").and_then(|v| v.as_str()) == Some("user") {
            if let Some(arr) = o.pointer("/message/content").and_then(|v| v.as_array()) {
                for b in arr {
                    if b.get("type").and_then(|v| v.as_str()) == Some("tool_result")
                        && b.get("is_error").and_then(|v| v.as_bool()) == Some(true)
                    {
                        if let Some(tid) = b.get("tool_use_id").and_then(|v| v.as_str()) {
                            err_tool_ids.insert(tid.to_string());
                        }
                    }
                }
            }
        }
    }

    // Identify API errors, refusals, safety classifier meta prompts, interrupted prompts, and retries
    let mut drop_set: HashSet<usize> = HashSet::new();
    for (pos, &idx) in expanded_indices.iter().enumerate() {
        let o = &all_objs[idx];
        let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let is_api_err = o.get("isApiErrorMessage").and_then(|v| v.as_bool()) == Some(true);
        let is_refusal = t == "assistant"
            && o.pointer("/message/stop_reason").and_then(|v| v.as_str()) == Some("refusal");
        let is_safety_meta = t == "user"
            && o.get("isMeta").and_then(|v| v.as_bool()) == Some(true)
            && o.pointer("/message/content")
                .and_then(|v| v.as_str())
                .map(|s| s.contains("stopped by a safety classifier"))
                .unwrap_or(false);
        let is_interrupted = t == "user"
            && o.pointer("/message/content")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.len() == 1
                        && a[0].get("type").and_then(|v| v.as_str()) == Some("text")
                        && a[0]
                            .get("text")
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim() == "[Request interrupted by user]")
                            .unwrap_or(false)
                })
                .unwrap_or(false);

        if is_safety_meta || is_interrupted {
            drop_set.insert(idx);
            continue;
        }
        if is_api_err || is_refusal {
            drop_set.insert(idx);
            if pos > 0 {
                let prev_idx = expanded_indices[pos - 1];
                let po = &all_objs[prev_idx];
                if po.get("type").and_then(|v| v.as_str()) == Some("assistant") {
                    if let Some(arr) = po.pointer("/message/content").and_then(|v| v.as_array()) {
                        if arr
                            .iter()
                            .all(|b| b.get("type").and_then(|v| v.as_str()) == Some("thinking"))
                        {
                            drop_set.insert(prev_idx);
                        }
                    }
                }
            }
            if is_api_err {
                // Check if preceded by a user record (tool_result or prompt) and followed by "继续"
                let mut prev_real = None;
                for k in (0..pos).rev() {
                    let pidx = expanded_indices[k];
                    if drop_set.contains(&pidx)
                        || all_objs[pidx].get("type").and_then(|v| v.as_str()) == Some("attachment")
                    {
                        continue;
                    }
                    prev_real = Some(&all_objs[pidx]);
                    break;
                }
                if prev_real
                    .and_then(|p| p.get("type"))
                    .and_then(|v| v.as_str())
                    == Some("user")
                {
                    for k in (pos + 1)..expanded_indices.len().min(pos + 4) {
                        let nidx = expanded_indices[k];
                        let no = &all_objs[nidx];
                        let nt = no.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        let nst = no.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
                        if nt == "system" && nst == "turn_duration" {
                            drop_set.insert(nidx);
                            continue;
                        }
                        if nt == "user" {
                            if let Some(s) = no.pointer("/message/content").and_then(|v| v.as_str()) {
                                if matches!(s.trim(), "继续" | "继续吧" | "continue") {
                                    drop_set.insert(nidx);
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
    }

    let mut stats = CleanStats {
        orig_lines: all_objs.len(),
        orig_bytes,
        ..Default::default()
    };

    // Estimate original active tokens from latest assistant usage
    for &idx in expanded_indices.iter().rev() {
        if let Some(u) = all_objs[idx].pointer("/message/usage") {
            let inp = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
            let cr = u
                .get("cache_read_input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let cc = u
                .get("cache_creation_input_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            stats.orig_tokens_est = (inp + cr + cc) as usize;
            break;
        }
    }

    let mut kept: Vec<Value> = Vec::new();
    for &idx in &expanded_indices {
        if drop_set.contains(&idx) {
            stats.dropped_err_or_refusal += 1;
            continue;
        }
        let mut obj = all_objs[idx].clone();
        obj.as_object_mut().map(|m| m.remove("_line"));
        let t = obj.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let st = obj.get("subtype").and_then(|v| v.as_str()).unwrap_or("").to_string();

        match t.as_str() {
            "system" => {
                if st == "compact_boundary" {
                    obj["logicalParentUuid"] = Value::Null;
                    kept.push(obj);
                } else if matches!(
                    st.as_str(),
                    "turn_duration"
                        | "away_summary"
                        | "local_command"
                        | "informational"
                        | "model_refusal_no_fallback"
                        | "model_refusal_fallback"
                        | "stop_hook_summary"
                ) {
                    stats.dropped_sys_noise += 1;
                } else {
                    kept.push(obj);
                }
            }
            "attachment" => {
                stats.dropped_attachments += 1;
            }
            "user" => {
                if let Some(s) = obj.pointer("/message/content").and_then(|v| v.as_str()) {
                    if s.contains("<local-command-caveat>")
                        || s.contains("<command-name>")
                        || s.contains("<local-command-stdout>")
                    {
                        stats.dropped_local_cmd += 1;
                        continue;
                    }
                } else if let Some(arr) = obj
                    .pointer_mut("/message/content")
                    .and_then(|v| v.as_array_mut())
                {
                    let mut new_blocks = Vec::new();
                    for mut b in arr.drain(..) {
                        let bt = b.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        if bt == "tool_result" {
                            if let Some(tid) = b.get("tool_use_id").and_then(|v| v.as_str()) {
                                if err_tool_ids.contains(tid) {
                                    stats.dropped_err_tools += 1;
                                    continue;
                                }
                            }
                            if let Some(tc) = b.get_mut("content") {
                                trim_tool_result_content(
                                    tc,
                                    args.max_tool_chars,
                                    args.keep_images,
                                    &mut stats,
                                );
                            }
                        } else if bt == "image" && !args.keep_images {
                            stats.omitted_images += 1;
                            b = json!({"type": "text", "text": "[image omitted for context compaction]"});
                        }
                        new_blocks.push(b);
                    }
                    if new_blocks.is_empty() {
                        continue;
                    }
                    *arr = new_blocks;
                }
                if let Some(tur) = obj.get_mut("toolUseResult") {
                    trim_tool_use_result_meta(tur);
                }
                kept.push(obj);
            }
            "assistant" => {
                if let Some(arr) = obj
                    .pointer_mut("/message/content")
                    .and_then(|v| v.as_array_mut())
                {
                    let mut new_blocks = Vec::new();
                    for b in arr.drain(..) {
                        let bt = b.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        if bt == "thinking" && !args.keep_thinking {
                            stats.dropped_thinking += 1;
                            continue;
                        }
                        if bt == "tool_use" {
                            if let Some(id) = b.get("id").and_then(|v| v.as_str()) {
                                if err_tool_ids.contains(id) {
                                    continue;
                                }
                            }
                        }
                        new_blocks.push(b);
                    }
                    if new_blocks.is_empty() {
                        continue;
                    }
                    *arr = new_blocks;
                }
                // Merge adjacent assistant records if intermediate failed tool_call was removed
                if let Some(prev) = kept.last() {
                    if prev.get("type").and_then(|v| v.as_str()) == Some("assistant") {
                        let prev_id = prev.pointer("/message/id").and_then(|v| v.as_str());
                        let cur_id = obj.pointer("/message/id").and_then(|v| v.as_str());
                        if prev_id.is_some() && prev_id != cur_id {
                            obj["message"]["id"] = json!(prev_id.unwrap());
                            stats.merged_assistant += 1;
                        }
                    }
                }
                kept.push(obj);
            }
            _ => {
                kept.push(obj);
            }
        }
    }

    // Re-link parentUuid
    let mut prev_uuid: Option<String> = None;
    for obj in &mut kept {
        obj["parentUuid"] = match &prev_uuid {
            Some(u) => json!(u),
            None => Value::Null,
        };
        prev_uuid = obj.get("uuid").and_then(|v| v.as_str()).map(|s| s.to_string());
    }

    // Verify integrity before writing
    let api_chars = verify_cleaned_chain(&kept)?;
    stats.new_tokens_est = (api_chars as f64 / 3.2) as usize;

    let mut out_records = kept;
    for k in ["mode", "permission-mode", "ai-title", "last-prompt"] {
        if let Some(v) = tail_meta.get(k) {
            out_records.push(v.clone());
        }
    }
    stats.new_lines = out_records.len();

    if args.dry_run {
        eprintln!(
            "[DRY-RUN] {}\n  lines: {} -> {} | size: {:.2}MB -> (est.) | tokens: ~{} -> ~{}",
            path.display(),
            stats.orig_lines,
            stats.new_lines,
            stats.orig_bytes as f64 / (1024.0 * 1024.0),
            stats.orig_tokens_est,
            stats.new_tokens_est
        );
        print_stats(&stats);
        return Ok(stats);
    }

    // Write temp file and atomically replace after backup
    let tmp_path = path.with_extension("jsonl.tmp");
    {
        let tf = File::create(&tmp_path)?;
        let mut w = BufWriter::new(tf);
        for rec in &out_records {
            serde_json::to_writer(&mut w, rec)?;
            w.write_all(b"\n")?;
        }
        w.flush()?;
    }
    stats.new_bytes = fs::metadata(&tmp_path)?.len();

    if !args.no_backup {
        let ts = Local::now().format("%Y%m%d_%H%M%S");
        let bak_name = format!(
            "{}.bak.{}",
            path.file_name().unwrap().to_string_lossy(),
            ts
        );
        let bak_path = path.with_file_name(bak_name);
        fs::copy(path, &bak_path)?;
    }
    fs::rename(&tmp_path, path)?;

    eprintln!(
        "[OK] {}\n  lines: {} -> {} | size: {:.2}MB -> {:.2}KB (-{:.2}%) | tokens: ~{} -> ~{}",
        path.display(),
        stats.orig_lines,
        stats.new_lines,
        stats.orig_bytes as f64 / (1024.0 * 1024.0),
        stats.new_bytes as f64 / 1024.0,
        (1.0 - stats.new_bytes as f64 / stats.orig_bytes.max(1) as f64) * 100.0,
        stats.orig_tokens_est,
        stats.new_tokens_est
    );
    print_stats(&stats);
    Ok(stats)
}

/// Inspect active chain records of a Claude Code session for GUI display.
pub fn inspect_messages_json(path: &Path) -> Result<Value> {
    let orig_bytes = fs::metadata(path)?.len();
    let f = File::open(path)?;
    let reader = BufReader::new(f);
    let mut all_objs: Vec<Value> = Vec::new();
    let mut by_uuid: HashMap<String, usize> = HashMap::new();
    for (i, line) in reader.lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let mut obj: Value = serde_json::from_str(&line)
            .with_context(|| format!("JSON parse error at line {}", i + 1))?;
        if let Some(u) = obj.get("uuid").and_then(|v| v.as_str()) {
            by_uuid.insert(u.to_string(), all_objs.len());
        }
        obj["_bytes"] = json!(line.len());
        all_objs.push(obj);
    }
    if all_objs.is_empty() {
        return Ok(json!({ "total_lines": 0, "size_bytes": orig_bytes, "active_tokens": 0, "items": [] }));
    }

    let last_uuid_idx = all_objs
        .iter()
        .rposition(|o| o.get("uuid").and_then(|v| v.as_str()).is_some())
        .unwrap_or(0);
    let mut chain_indices = Vec::new();
    let mut seen = HashSet::new();
    let mut cur = Some(last_uuid_idx);
    while let Some(idx) = cur {
        let u = match all_objs[idx].get("uuid").and_then(|v| v.as_str()) {
            Some(s) => s.to_string(),
            None => break,
        };
        if !seen.insert(u) {
            break;
        }
        chain_indices.push(idx);
        let pu = all_objs[idx].get("parentUuid").and_then(|v| v.as_str());
        cur = pu.and_then(|p| by_uuid.get(p).copied());
    }
    chain_indices.reverse();

    let mut active_tokens = 0u64;
    for &idx in chain_indices.iter().rev() {
        if let Some(u) = all_objs[idx].pointer("/message/usage") {
            let inp = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
            let cr = u.get("cache_read_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
            let cc = u.get("cache_creation_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
            active_tokens = inp + cr + cc;
            break;
        }
    }

    let mut items = Vec::new();
    for (pos, &idx) in chain_indices.iter().enumerate() {
        let o = &all_objs[idx];
        let uuid = o.get("uuid").and_then(|v| v.as_str()).unwrap_or("");
        let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let st = o.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
        let bytes = o.get("_bytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let is_api_err = o.get("isApiErrorMessage").and_then(|v| v.as_bool()) == Some(true);
        let is_refusal = (t == "assistant"
            && o.pointer("/message/stop_reason").and_then(|v| v.as_str()) == Some("refusal"))
            || st.contains("refusal")
            || (o.get("isMeta").and_then(|v| v.as_bool()) == Some(true)
                && o.pointer("/message/content")
                    .and_then(|v| v.as_str())
                    .map(|s| s.contains("stopped by a safety classifier"))
                    .unwrap_or(false));

        let mut has_err_tool = false;
        let mut has_image = false;
        let mut is_thinking_only = false;
        let mut kind = if !st.is_empty() { format!("{t}:{st}") } else { t.to_string() };
        let preview = if t == "user" || t == "assistant" {
            let c = &o["message"]["content"];
            if let Some(s) = c.as_str() {
                if s.contains("<local-command-caveat>") || s.contains("<command-name>") {
                    kind = "local_cmd".to_string();
                }
                s.chars().take(180).collect::<String>()
            } else if let Some(arr) = c.as_array() {
                is_thinking_only = !arr.is_empty()
                    && arr.iter().all(|b| b.get("type").and_then(|v| v.as_str()) == Some("thinking"));
                let mut parts = Vec::new();
                for b in arr {
                    let bt = b.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match bt {
                        "text" => {
                            let txt = b.get("text").and_then(|v| v.as_str()).unwrap_or("");
                            parts.push(txt.chars().take(140).collect::<String>());
                        }
                        "tool_use" => {
                            let nm = b.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                            parts.push(format!("[tool_use:{nm}]"));
                        }
                        "tool_result" => {
                            let err = b.get("is_error").and_then(|v| v.as_bool()) == Some(true);
                            if err { has_err_tool = true; }
                            let tc = &b["content"];
                            let snippet = if let Some(s) = tc.as_str() {
                                s.chars().take(100).collect::<String>()
                            } else if let Some(sa) = tc.as_array() {
                                if sa.iter().any(|x| x.get("type").and_then(|v| v.as_str()) == Some("image")) {
                                    has_image = true;
                                    "[image]".to_string()
                                } else {
                                    sa.iter()
                                        .filter_map(|x| x.get("text").and_then(|v| v.as_str()))
                                        .collect::<Vec<_>>()
                                        .join(" ")
                                        .chars()
                                        .take(100)
                                        .collect()
                                }
                            } else {
                                String::new()
                            };
                            parts.push(format!("[tool_result{}]: {snippet}", if err { ":ERR" } else { "" }));
                        }
                        "thinking" => {
                            let len = b.get("thinking").and_then(|v| v.as_str()).map(|s| s.len()).unwrap_or(0);
                            parts.push(format!("[thinking {len} chars]"));
                        }
                        "image" => {
                            has_image = true;
                            parts.push("[image]".to_string());
                        }
                        _ => parts.push(format!("[{bt}]")),
                    }
                }
                parts.join(" | ").chars().take(200).collect()
            } else {
                String::new()
            }
        } else {
            o.get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(140)
                .collect()
        };

        let is_err = is_api_err || has_err_tool;
        items.push(json!({
            "pos": pos,
            "uuid": uuid,
            "kind": kind,
            "bytes": bytes,
            "is_error": is_err,
            "is_refusal": is_refusal,
            "is_thinking_only": is_thinking_only,
            "has_image": has_image,
            "preview": preview.replace('\n', " "),
        }));
    }

    Ok(json!({
        "total_lines": all_objs.len(),
        "active_count": chain_indices.len(),
        "size_bytes": orig_bytes,
        "active_tokens": active_tokens,
        "items": items,
    }))
}

/// Return full readable content of a single Claude Code record by UUID.
pub fn get_message_detail_json(path: &Path, target_uuid: &str) -> Result<Value> {
    let f = File::open(path)?;
    let reader = BufReader::new(f);
    for line in reader.lines() {
        let line = line?;
        if !line.contains(target_uuid) {
            continue;
        }
        let o: Value = serde_json::from_str(&line)?;
        if o.get("uuid").and_then(|v| v.as_str()) != Some(target_uuid) {
            continue;
        }
        let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let st = o.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
        let ts = o.get("timestamp").and_then(|v| v.as_str()).unwrap_or("");
        let mut sections: Vec<Value> = Vec::new();
        if t == "user" || t == "assistant" {
            let c = &o["message"]["content"];
            if let Some(s) = c.as_str() {
                sections.push(json!({ "label": if t == "user" { "用户消息" } else { "回复文本" }, "text": s }));
            } else if let Some(arr) = c.as_array() {
                for b in arr {
                    let bt = b.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match bt {
                        "text" => {
                            let txt = b.get("text").and_then(|v| v.as_str()).unwrap_or("");
                            sections.push(json!({ "label": "文本", "text": txt }));
                        }
                        "thinking" => {
                            let txt = b.get("thinking").and_then(|v| v.as_str()).unwrap_or("");
                            sections.push(json!({ "label": "Thinking", "text": txt }));
                        }
                        "tool_use" => {
                            let nm = b.get("name").and_then(|v| v.as_str()).unwrap_or("tool");
                            let inp = serde_json::to_string_pretty(&b["input"]).unwrap_or_default();
                            sections.push(json!({ "label": format!("工具调用: {nm}"), "text": inp }));
                        }
                        "tool_result" => {
                            let err = b.get("is_error").and_then(|v| v.as_bool()) == Some(true);
                            let tc = &b["content"];
                            let txt = if let Some(s) = tc.as_str() {
                                s.to_string()
                            } else if let Some(sa) = tc.as_array() {
                                sa.iter()
                                    .map(|x| {
                                        if x.get("type").and_then(|v| v.as_str()) == Some("image") {
                                            "[Base64 图片内容已省略预览]".to_string()
                                        } else {
                                            x.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string()
                                        }
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            } else {
                                serde_json::to_string_pretty(tc).unwrap_or_default()
                            };
                            sections.push(json!({
                                "label": if err { "工具返回 (报错)" } else { "工具返回" },
                                "text": txt,
                                "is_error": err
                            }));
                        }
                        "image" => {
                            sections.push(json!({ "label": "图片", "text": "[Base64 图片内容已省略预览]" }));
                        }
                        other => {
                            let txt = serde_json::to_string_pretty(b).unwrap_or_default();
                            sections.push(json!({ "label": other, "text": txt }));
                        }
                    }
                }
            }
        } else {
            let txt = o
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| serde_json::to_string_pretty(&o).unwrap_or_default());
            sections.push(json!({ "label": if st.is_empty() { t } else { st }, "text": txt }));
        }
        return Ok(json!({
            "uuid": target_uuid,
            "type": t,
            "subtype": st,
            "timestamp": ts,
            "bytes": line.len(),
            "sections": sections,
        }));
    }
    bail!("Message UUID not found: {target_uuid}")
}

/// Manually delete selected UUIDs from a Claude Code session active chain,
/// automatically removing paired tool_use/tool_result blocks and verifying integrity.
pub fn delete_uuids_from_file(path: &Path, uuids: &[String], force: bool) -> Result<CleanStats> {
    if !force {
        let proj = path
            .parent()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let active = active_claude_cwds();
        if let Some(cwd) = is_project_busy(&proj, &active) {
            bail!("Claude is currently running in {cwd}. Close it or enable Force.");
        }
    }
    let del_set: HashSet<&str> = uuids.iter().map(|s| s.as_str()).collect();
    if del_set.is_empty() {
        bail!("No UUIDs selected");
    }

    let orig_bytes = fs::metadata(path)?.len();
    let f = File::open(path)?;
    let reader = BufReader::new(f);
    let mut all_objs: Vec<Value> = Vec::new();
    let mut by_uuid: HashMap<String, usize> = HashMap::new();
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let obj: Value = serde_json::from_str(&line)?;
        if let Some(u) = obj.get("uuid").and_then(|v| v.as_str()) {
            by_uuid.insert(u.to_string(), all_objs.len());
        }
        all_objs.push(obj);
    }

    let last_uuid_idx = all_objs
        .iter()
        .rposition(|o| o.get("uuid").and_then(|v| v.as_str()).is_some())
        .context("No uuid record found")?;
    let mut chain_indices = Vec::new();
    let mut seen = HashSet::new();
    let mut cur = Some(last_uuid_idx);
    while let Some(idx) = cur {
        let u = all_objs[idx]["uuid"].as_str().unwrap().to_string();
        if !seen.insert(u) {
            break;
        }
        chain_indices.push(idx);
        let pu = all_objs[idx].get("parentUuid").and_then(|v| v.as_str());
        cur = pu.and_then(|p| by_uuid.get(p).copied());
    }
    chain_indices.reverse();
    let root_line = chain_indices[0];

    // Collect tool IDs belonging to any deleted records so we drop their matching partner too
    let mut drop_tids: HashSet<String> = HashSet::new();
    for &idx in &chain_indices {
        let o = &all_objs[idx];
        let u = o.get("uuid").and_then(|v| v.as_str()).unwrap_or("");
        if del_set.contains(u) {
            if let Some(arr) = o.pointer("/message/content").and_then(|v| v.as_array()) {
                for b in arr {
                    if let Some(id) = b.get("id").and_then(|v| v.as_str()) {
                        drop_tids.insert(id.to_string());
                    }
                    if let Some(tid) = b.get("tool_use_id").and_then(|v| v.as_str()) {
                        drop_tids.insert(tid.to_string());
                    }
                }
            }
        }
    }

    let mut kept: Vec<Value> = Vec::new();
    let mut dropped_count = 0usize;
    for &idx in &chain_indices {
        let mut obj = all_objs[idx].clone();
        let u = obj.get("uuid").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if del_set.contains(u.as_str()) {
            dropped_count += 1;
            continue;
        }
        let t = obj.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if (t == "user" || t == "assistant") && !drop_tids.is_empty() {
            if let Some(arr) = obj.pointer_mut("/message/content").and_then(|v| v.as_array_mut()) {
                arr.retain(|b| {
                    let bt = b.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if bt == "tool_use" {
                        if let Some(id) = b.get("id").and_then(|v| v.as_str()) {
                            return !drop_tids.contains(id);
                        }
                    } else if bt == "tool_result" {
                        if let Some(tid) = b.get("tool_use_id").and_then(|v| v.as_str()) {
                            return !drop_tids.contains(tid);
                        }
                    }
                    true
                });
                if arr.is_empty() {
                    dropped_count += 1;
                    continue;
                }
            }
        }
        if t == "assistant" {
            if let Some(prev) = kept.last() {
                if prev.get("type").and_then(|v| v.as_str()) == Some("assistant") {
                    let pid = prev.pointer("/message/id").and_then(|v| v.as_str());
                    let cid = obj.pointer("/message/id").and_then(|v| v.as_str());
                    if pid.is_some() && pid != cid {
                        obj["message"]["id"] = json!(pid.unwrap());
                    }
                }
            }
        }
        kept.push(obj);
    }

    let mut prev_u: Option<String> = None;
    for obj in &mut kept {
        obj["parentUuid"] = match &prev_u {
            Some(u) => json!(u),
            None => Value::Null,
        };
        prev_u = obj.get("uuid").and_then(|v| v.as_str()).map(|s| s.to_string());
    }

    let api_chars = verify_cleaned_chain(&kept)?;

    let mut tail_meta: BTreeMap<String, Value> = BTreeMap::new();
    for o in &all_objs[root_line..] {
        if o.get("uuid").is_none() {
            if let Some(t) = o.get("type").and_then(|v| v.as_str()) {
                if matches!(t, "mode" | "permission-mode" | "ai-title" | "last-prompt") {
                    tail_meta.insert(t.to_string(), o.clone());
                }
            }
        }
    }
    let mut out_records = kept;
    for k in ["mode", "permission-mode", "ai-title", "last-prompt"] {
        if let Some(v) = tail_meta.get(k) {
            out_records.push(v.clone());
        }
    }

    let tmp_path = path.with_extension("jsonl.tmp");
    {
        let tf = File::create(&tmp_path)?;
        let mut w = BufWriter::new(tf);
        for rec in &out_records {
            serde_json::to_writer(&mut w, rec)?;
            w.write_all(b"\n")?;
        }
        w.flush()?;
    }
    let new_bytes = fs::metadata(&tmp_path)?.len();
    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let bak_path = path.with_file_name(format!("{}.bak.{}", path.file_name().unwrap().to_string_lossy(), ts));
    fs::copy(path, &bak_path)?;
    fs::rename(&tmp_path, path)?;

    Ok(CleanStats {
        orig_lines: all_objs.len(),
        orig_bytes,
        new_lines: out_records.len(),
        new_bytes,
        new_tokens_est: (api_chars as f64 / 3.2) as usize,
        dropped_err_or_refusal: dropped_count,
        ..Default::default()
    })
}

fn trim_str_keep_ends(s: &str, max_chars: usize) -> Option<String> {
    if max_chars == 0 {
        return None;
    }
    let char_cnt = s.chars().count();
    if char_cnt <= max_chars {
        return None;
    }
    let head_len = (max_chars * 4) / 9;
    let tail_len = (max_chars * 2) / 9;
    let omitted = char_cnt.saturating_sub(head_len + tail_len);
    let head: String = s.chars().take(head_len).collect();
    let tail: String = s.chars().skip(char_cnt - tail_len).collect();
    Some(format!("{head}\n... [trimmed {omitted} chars] ...\n{tail}"))
}

fn trim_tool_result_content(
    tc: &mut Value,
    max_chars: usize,
    keep_images: bool,
    stats: &mut CleanStats,
) {
    if let Some(s) = tc.as_str() {
        if let Some(trimmed) = trim_str_keep_ends(s, max_chars) {
            *tc = Value::String(trimmed);
            stats.trimmed_tool_results += 1;
        }
    } else if let Some(arr) = tc.as_array_mut() {
        for sub in arr.iter_mut() {
            let st = sub.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if st == "image" && !keep_images {
                *sub = json!({"type": "text", "text": "[image omitted for context compaction]"});
                stats.omitted_images += 1;
            } else if st == "text" {
                if let Some(txt) = sub.get("text").and_then(|v| v.as_str()) {
                    if let Some(trimmed) = trim_str_keep_ends(txt, max_chars) {
                        sub["text"] = Value::String(trimmed);
                        stats.trimmed_tool_results += 1;
                    }
                }
            }
        }
    }
}

fn trim_tool_use_result_meta(tur: &mut Value) {
    if let Some(s) = tur.as_str() {
        if let Some(t) = trim_str_keep_ends(s, 1000) {
            *tur = Value::String(t);
        }
    } else if tur.is_array() {
        let len = serde_json::to_string(tur).map(|s| s.len()).unwrap_or(0);
        if len > 1500 {
            *tur = Value::String("[trimmed]".to_string());
        }
    } else if let Some(obj) = tur.as_object_mut() {
        for k in ["stdout", "stderr", "content"] {
            if let Some(s) = obj.get(k).and_then(|v| v.as_str()) {
                if let Some(t) = trim_str_keep_ends(s, 1000) {
                    obj.insert(k.to_string(), Value::String(t));
                }
            }
        }
        if let Some(fobj) = obj.get_mut("file").and_then(|v| v.as_object_mut()) {
            for k in ["content", "base64"] {
                if let Some(s) = fobj.get(k).and_then(|v| v.as_str()) {
                    if let Some(t) = trim_str_keep_ends(s, 800) {
                        fobj.insert(k.to_string(), Value::String(t));
                    }
                }
            }
        }
    }
}

fn verify_cleaned_chain(kept: &[Value]) -> Result<usize> {
    let mut seen = HashSet::new();
    let mut prev: Option<String> = None;
    for (i, o) in kept.iter().enumerate() {
        let u = o
            .get("uuid")
            .and_then(|v| v.as_str())
            .with_context(|| format!("missing uuid at kept[{i}]"))?;
        if !seen.insert(u.to_string()) {
            bail!("duplicate uuid {u}");
        }
        let pu = o.get("parentUuid").and_then(|v| v.as_str());
        if pu != prev.as_deref() {
            bail!("broken parentUuid at kept[{i}]");
        }
        prev = Some(u.to_string());
    }

    struct Turn {
        role: String,
        id: Option<String>,
        is_tr: bool,
        blocks: Vec<Value>,
        text_len: usize,
    }

    let mut turns: Vec<Turn> = Vec::new();
    for o in kept {
        let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if t != "user" && t != "assistant" {
            continue;
        }
        let role = o
            .pointer("/message/role")
            .and_then(|v| v.as_str())
            .unwrap_or(t)
            .to_string();
        let mid = o
            .pointer("/message/id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let content = &o["message"]["content"];
        let (is_tr, blocks, text_len) = if let Some(arr) = content.as_array() {
            let all_tr = role == "user"
                && !arr.is_empty()
                && arr
                    .iter()
                    .all(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_result"));
            let len = serde_json::to_string(arr).map(|s| s.len()).unwrap_or(0);
            (all_tr, arr.clone(), len)
        } else {
            let len = content.as_str().map(|s| s.len()).unwrap_or(0);
            (false, Vec::new(), len)
        };

        if role == "assistant"
            && turns
                .last()
                .map(|x| x.role == "assistant" && x.id == mid)
                .unwrap_or(false)
        {
            let last = turns.last_mut().unwrap();
            last.blocks.extend(blocks);
            last.text_len += text_len;
        } else if is_tr && turns.last().map(|x| x.role == "user" && x.is_tr).unwrap_or(false) {
            let last = turns.last_mut().unwrap();
            last.blocks.extend(blocks);
            last.text_len += text_len;
        } else {
            turns.push(Turn {
                role,
                id: mid,
                is_tr,
                blocks,
                text_len,
            });
        }
    }

    let mut total_chars = 0usize;
    for (i, m) in turns.iter().enumerate() {
        total_chars += m.text_len;
        if i > 0 && turns[i - 1].role == "assistant" && m.role == "assistant" {
            bail!("consecutive assistant turns at {i}");
        }
        if m.role == "assistant" {
            let use_ids: HashSet<&str> = m
                .blocks
                .iter()
                .filter(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_use"))
                .filter_map(|b| b.get("id").and_then(|v| v.as_str()))
                .collect();
            if !use_ids.is_empty() {
                let res_ids: HashSet<&str> = turns
                    .get(i + 1)
                    .filter(|n| n.role == "user")
                    .map(|n| {
                        n.blocks
                            .iter()
                            .filter(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_result"))
                            .filter_map(|b| b.get("tool_use_id").and_then(|v| v.as_str()))
                            .collect()
                    })
                    .unwrap_or_default();
                if !use_ids.is_subset(&res_ids) {
                    bail!("unmatched tool_use at turn {i}");
                }
            }
        } else if m.role == "user" {
            let res_ids: HashSet<&str> = m
                .blocks
                .iter()
                .filter(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_result"))
                .filter_map(|b| b.get("tool_use_id").and_then(|v| v.as_str()))
                .collect();
            if !res_ids.is_empty() {
                let use_ids: HashSet<&str> = i
                    .checked_sub(1)
                    .and_then(|p| turns.get(p))
                    .filter(|p| p.role == "assistant")
                    .map(|p| {
                        p.blocks
                            .iter()
                            .filter(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_use"))
                            .filter_map(|b| b.get("id").and_then(|v| v.as_str()))
                            .collect()
                    })
                    .unwrap_or_default();
                if !res_ids.is_subset(&use_ids) {
                    bail!("unmatched tool_result at turn {i}");
                }
            }
        }
    }
    Ok(total_chars)
}

fn print_stats(s: &CleanStats) {
    eprintln!(
        "  dropped: err/refusal={}, err_tools={}, thinking={}, attachments={}, local_cmd={}, sys_noise={}",
        s.dropped_err_or_refusal,
        s.dropped_err_tools,
        s.dropped_thinking,
        s.dropped_attachments,
        s.dropped_local_cmd,
        s.dropped_sys_noise
    );
    eprintln!(
        "  trimmed: images={}, large_tool_results={}, merged_assistant={}",
        s.omitted_images, s.trimmed_tool_results, s.merged_assistant
    );
}

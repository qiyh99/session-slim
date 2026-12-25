use crate::agy::{self, PruneArgs, RollbackArgs};
use crate::cc::{self, CcCleanArgs};
use crate::sync;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

/// Run a single JSON action from CLI args (with optional JSON object on stdin) and print JSON to stdout.
pub fn run(action: &str) -> Result<()> {
    let mut stdin_buf = String::new();
    if !matches!(action, "cc-sessions" | "cc-projects" | "agy-sessions" | "agy-projects") {
        let _ = io::stdin().read_to_string(&mut stdin_buf);
    }
    let req: Value = if stdin_buf.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&stdin_buf)?
    };

    let res = dispatch(action, &req);
    match res {
        Ok(val) => {
            println!("{}", serde_json::to_string(&val)?);
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::to_string(&json!({ "ok": false, "error": format!("{e:#}") }))?
            );
        }
    }
    Ok(())
}

fn dispatch(action: &str, req: &Value) -> Result<Value> {
    match action {
        "cc-sessions" => {
            let active_cwds = cc::active_claude_cwds();
            let files = cc::discover_jsonl_files()?;
            let mut sessions = Vec::new();
            for (proj, p) in files {
                let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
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
                sessions.push(json!({
                    "project": proj,
                    "project_label": project_label,
                    "title": title,
                    "subtitle": subtitle,
                    "id": id,
                    "path": p.to_string_lossy(),
                    "size_bytes": sz,
                    "lines": lines,
                    "busy": busy,
                }));
            }
            Ok(json!({ "ok": true, "sessions": sessions }))
        }
        "cc-projects" => {
            let projects: Vec<Value> = cc::list_projects()?
                .into_iter()
                .map(|(dir, cwd)| json!({ "dir": dir, "cwd": cwd }))
                .collect();
            Ok(json!({ "ok": true, "projects": projects }))
        }
        "cc-messages" => {
            let p = req["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
            let data = cc::inspect_messages_json(&PathBuf::from(p))?;
            Ok(json!({ "ok": true, "data": data }))
        }
        "cc-message" => {
            let p = req["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
            let uuid = req["uuid"].as_str().ok_or_else(|| anyhow::anyhow!("missing uuid"))?;
            let data = cc::get_message_detail_json(&PathBuf::from(p), uuid)?;
            Ok(json!({ "ok": true, "data": data }))
        }
        "cc-clean" => {
            let dry_run = req["dry_run"].as_bool().unwrap_or(false);
            let keep_thinking = req["keep_thinking"].as_bool().unwrap_or(false);
            let keep_images = req["keep_images"].as_bool().unwrap_or(false);
            let force = req["force"].as_bool().unwrap_or(false);
            let all = req["all"].as_bool().unwrap_or(false);
            let args = CcCleanArgs {
                target: None,
                all,
                min_mb: 1.0,
                dry_run,
                keep_thinking,
                keep_images,
                max_tool_chars: 1800,
                force,
                no_backup: false,
            };
            if all {
                let active = if force || dry_run { Vec::new() } else { cc::active_claude_cwds() };
                let mut ok_cnt = 0usize;
                let mut skip_cnt = 0usize;
                for (proj, p) in cc::discover_jsonl_files()? {
                    if fs::metadata(&p).map(|m| m.len()).unwrap_or(0) < 1024 * 1024 {
                        continue;
                    }
                    if !force && !dry_run && cc::is_project_busy(&proj, &active).is_some() {
                        skip_cnt += 1;
                        continue;
                    }
                    if cc::clean_one_file(&p, &args).is_ok() {
                        ok_cnt += 1;
                    }
                }
                Ok(json!({ "ok": true, "ok_count": ok_cnt, "skip_count": skip_cnt }))
            } else {
                let p_str = req["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
                let p = PathBuf::from(p_str);
                if !force && !dry_run {
                    let proj = p
                        .parent()
                        .and_then(|d| d.file_name())
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let active = cc::active_claude_cwds();
                    if let Some(cwd) = cc::is_project_busy(&proj, &active) {
                        bail!("Claude Code 正在 {cwd} 中运行，请先退出或开启「强制执行」");
                    }
                }
                let s = cc::clean_one_file(&p, &args)?;
                Ok(json!({
                    "ok": true,
                    "dry_run": dry_run,
                    "orig_bytes": s.orig_bytes,
                    "new_bytes": s.new_bytes,
                    "orig_lines": s.orig_lines,
                    "new_lines": s.new_lines,
                    "orig_tokens": s.orig_tokens_est,
                    "new_tokens": s.new_tokens_est,
                    "dropped_err_or_refusal": s.dropped_err_or_refusal,
                    "dropped_thinking": s.dropped_thinking,
                }))
            }
        }
        "cc-delete" => {
            let p_str = req["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
            let force = req["force"].as_bool().unwrap_or(false);
            let uuids: Vec<String> = req["uuids"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let s = cc::delete_uuids_from_file(&PathBuf::from(p_str), &uuids, force)?;
            Ok(json!({
                "ok": true,
                "dropped": s.dropped_err_or_refusal,
                "orig_bytes": s.orig_bytes,
                "new_bytes": s.new_bytes,
            }))
        }
        "cc-move" => {
            let p_str = req["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
            let target_dir = req["target_dir"].as_str().ok_or_else(|| anyhow::anyhow!("missing target_dir"))?;
            let target_cwd = req["target_cwd"].as_str().ok_or_else(|| anyhow::anyhow!("missing target_cwd"))?;
            let force = req["force"].as_bool().unwrap_or(false);
            let np = cc::move_session_to_project(&PathBuf::from(p_str), target_dir, target_cwd, force)?;
            Ok(json!({ "ok": true, "new_path": np.to_string_lossy() }))
        }
        "agy-status" => {
            let running = is_antigravity_running();
            let id = req["id"].as_str().unwrap_or("");
            let wal_active = if !id.is_empty() {
                if let Ok((_, p)) = agy::resolve_db_path(id) {
                    let wp = PathBuf::from(format!("{}-wal", p.display()));
                    wp.exists() && fs::metadata(&wp).map(|m| m.len() > 0).unwrap_or(false)
                } else {
                    false
                }
            } else {
                false
            };
            Ok(json!({ "ok": true, "running": running, "wal_active": wal_active }))
        }
        "agy-quit" => {
            crate::platform::quit_antigravity_gracefully()?;
            Ok(json!({ "ok": true }))
        }
        "agy-relaunch" => {
            crate::platform::relaunch_antigravity();
            Ok(json!({ "ok": true }))
        }
        "agy-sessions" => {
            let data = agy::list_sessions_json()?;
            Ok(json!({ "ok": true, "sessions": data["sessions"] }))
        }
        "agy-projects" => {
            let data = agy::list_projects_json()?;
            Ok(json!({ "ok": true, "projects": data["projects"] }))
        }
        "agy-steps" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let only_errors = req["only_errors"].as_bool().unwrap_or(false);
            let limit = req["limit"].as_i64().unwrap_or(500);
            let data = agy::inspect_steps_json(id, only_errors, 0, limit)?;
            Ok(json!({ "ok": true, "data": data }))
        }
        "agy-step" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let idx = req["idx"].as_i64().ok_or_else(|| anyhow::anyhow!("missing idx"))?;
            let data = agy::get_step_detail_json(id, idx)?;
            Ok(json!({ "ok": true, "data": data }))
        }
        "agy-auto-optimize" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?.to_string();
            let force = req["force"].as_bool().unwrap_or(false);
            let before = agy::inspect_steps_json(&id, false, 0, 1)?;
            agy::prune_conversation(PruneArgs {
                id: id.clone(),
                drop_errors: true,
                drop_steps: None,
                dry_run: false,
                force,
                no_backup: false,
            })?;
            let after = agy::inspect_steps_json(&id, false, 0, 1)?;
            Ok(json!({
                "ok": true,
                "before_steps": before["total_steps"],
                "after_steps": after["total_steps"],
                "before_bytes": before["size_bytes"],
                "after_bytes": after["size_bytes"],
                "dropped_errors": before["total_errors"],
            }))
        }
        "agy-rollback" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?.to_string();
            let drop_last_turns = req["drop_last_turns"].as_u64().unwrap_or(1) as usize;
            let force = req["force"].as_bool().unwrap_or(false);
            let before = agy::inspect_steps_json(&id, false, 0, 1)?;
            agy::rollback_conversation(RollbackArgs {
                id: id.clone(),
                to_step: None,
                drop_last_turns: Some(drop_last_turns),
                dry_run: false,
                force,
                no_backup: false,
            })?;
            let after = agy::inspect_steps_json(&id, false, 0, 1)?;
            Ok(json!({
                "ok": true,
                "before_steps": before["total_steps"],
                "after_steps": after["total_steps"],
                "before_bytes": before["size_bytes"],
                "after_bytes": after["size_bytes"],
            }))
        }
        "agy-delete-steps" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?.to_string();
            let force = req["force"].as_bool().unwrap_or(false);
            let indices: Vec<String> = req["step_indices"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_i64().map(|n| n.to_string())).collect())
                .unwrap_or_default();
            if indices.is_empty() {
                bail!("未选择任何步骤");
            }
            let before = agy::inspect_steps_json(&id, false, 0, 1)?;
            agy::prune_conversation(PruneArgs {
                id: id.clone(),
                drop_errors: false,
                drop_steps: Some(indices.join(",")),
                dry_run: false,
                force,
                no_backup: false,
            })?;
            let after = agy::inspect_steps_json(&id, false, 0, 1)?;
            Ok(json!({
                "ok": true,
                "before_steps": before["total_steps"],
                "after_steps": after["total_steps"],
                "before_bytes": before["size_bytes"],
                "after_bytes": after["size_bytes"],
            }))
        }
        "agy-clean-scratch" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let freed = agy::clean_scratch(id)?;
            Ok(json!({ "ok": true, "freed_bytes": freed }))
        }
        "agy-move" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?;
            let pid = req["target_project_id"].as_str().ok_or_else(|| anyhow::anyhow!("missing target_project_id"))?;
            let uri = req["target_workspace_uri"].as_str().ok_or_else(|| anyhow::anyhow!("missing target_workspace_uri"))?;
            let force = req["force"].as_bool().unwrap_or(false);
            let moved_subagents = agy::move_session_to_project(id, pid, uri, force)?;
            Ok(json!({ "ok": true, "moved_subagents": moved_subagents }))
        }
        "sync-cc-to-agy" => {
            let p = req["path"].as_str().ok_or_else(|| anyhow::anyhow!("missing path"))?;
            let pid = req["target_project_id"].as_str();
            let uri = req["target_workspace_uri"].as_str();
            sync::sync_cc_to_agy(&PathBuf::from(p), pid, uri)
        }
        "sync-agy-to-cc" => {
            let id = req["id"].as_str().ok_or_else(|| anyhow::anyhow!("missing id"))?;
            sync::sync_agy_to_cc(id)
        }
        "sync-links" => Ok(sync::load_links()),
        "sync-unlink" => {
            let cc_path = req["cc_path"].as_str();
            let agy_id = req["agy_id"].as_str();
            let removed = sync::unlink_session(cc_path, agy_id)?;
            Ok(json!({ "ok": true, "removed": removed }))
        }
        other => bail!("unknown json action: {other}"),
    }
}

fn is_antigravity_running() -> bool {
    crate::platform::is_antigravity_running()
}

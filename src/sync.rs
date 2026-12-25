use crate::agy;
use crate::cc;
use crate::pb::{self, PbField, PbValue};
use anyhow::{bail, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OpenFlags};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct CleanMessage {
    pub role: String, // "user" | "assistant"
    pub text: String,
    pub ts_sec: u64,
    pub ts_str: String,
}

fn links_file_path() -> Result<PathBuf> {
    let home = crate::platform::home_dir()?;
    let dir = home.join(".session-slim");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("sync_links.json"))
}

pub fn load_links() -> Value {
    let Ok(p) = links_file_path() else {
        return json!({ "links": [] });
    };
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({ "links": [] }))
}

pub fn unlink_session(cc_path: Option<&str>, agy_id: Option<&str>) -> Result<usize> {
    let mut v = load_links();
    let mut removed = 0usize;
    if let Some(a) = v["links"].as_array_mut() {
        let before = a.len();
        a.retain(|x| {
            let match_cc = cc_path.map(|p| x["cc_path"].as_str() == Some(p)).unwrap_or(false);
            let match_agy = agy_id.map(|id| x["agy_id"].as_str() == Some(id)).unwrap_or(false);
            !(match_cc || match_agy)
        });
        removed = before - a.len();
    }
    save_links(&v)?;
    Ok(removed)
}

fn save_links(v: &Value) -> Result<()> {
    let p = links_file_path()?;
    fs::write(p, serde_json::to_string_pretty(v)?)?;
    Ok(())
}

/// Deterministic UUID-formatted string from a seed (zero extra dependencies).
fn det_uuid(seed: &str) -> String {
    let fnv = |s: &str, init: u64| -> u64 {
        let mut h = init;
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    };
    let a = fnv(seed, 0xcbf29ce484222325);
    let b = fnv(&format!("salt:{seed}"), 0x84222325cbf29ce4);
    format!(
        "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        (a >> 32) as u32,
        ((a >> 16) & 0xffff) as u16,
        (a & 0x0fff) as u16,
        ((b >> 48) & 0x0fff) as u16,
        b & 0xffff_ffff_ffff
    )
}

fn msg_hash(role: &str, text: &str) -> String {
    let norm = format!("{role}:{}", text.trim());
    let mut h = 0xcbf29ce484222325u64;
    for b in norm.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn now_sec() -> u64 {
    Utc::now().timestamp().max(0) as u64
}

fn parse_iso_sec(s: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.timestamp().max(0) as u64)
        .unwrap_or_else(|_| now_sec())
}

/// Extract clean user/assistant conversation turns from a Claude Code .jsonl file.
pub fn extract_cc_turns(path: &Path) -> Result<(String, Vec<CleanMessage>)> {
    let meta = cc::extract_session_meta(path)?;
    let f = File::open(path)?;
    let reader = BufReader::new(f);

    let mut all_objs: Vec<Value> = Vec::new();
    let mut by_uuid: HashMap<String, usize> = HashMap::new();
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(u) = obj.get("uuid").and_then(|v| v.as_str()) {
            by_uuid.insert(u.to_string(), all_objs.len());
        }
        all_objs.push(obj);
    }
    if all_objs.is_empty() {
        return Ok((meta.title, Vec::new()));
    }

    let last_idx = all_objs
        .iter()
        .rposition(|o| o.get("uuid").and_then(|v| v.as_str()).is_some())
        .unwrap_or(0);
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut cur = Some(last_idx);
    while let Some(idx) = cur {
        let Some(u) = all_objs[idx].get("uuid").and_then(|v| v.as_str()) else {
            break;
        };
        if !seen.insert(u.to_string()) {
            break;
        }
        chain.push(idx);
        let pu = all_objs[idx].get("parentUuid").and_then(|v| v.as_str());
        cur = pu.and_then(|p| by_uuid.get(p).copied());
    }
    chain.reverse();

    let mut msgs: Vec<CleanMessage> = Vec::new();
    for idx in chain {
        let o = &all_objs[idx];
        let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if t != "user" && t != "assistant" {
            continue;
        }
        if o.get("isApiErrorMessage").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        if o.get("syncedFrom").is_some() {
            continue;
        }
        if o.get("isMeta").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        if o.pointer("/message/stop_reason").and_then(|v| v.as_str()) == Some("refusal") {
            continue;
        }
        let ts_str = o
            .get("timestamp")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ts_sec = if ts_str.is_empty() {
            now_sec()
        } else {
            parse_iso_sec(&ts_str)
        };

        let content = &o["message"]["content"];
        let text = if let Some(s) = content.as_str() {
            let trimmed = s.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("<local-command")
                || trimmed.starts_with("<command-name>")
                || trimmed.starts_with("<local-command-stdout>")
            {
                String::new()
            } else {
                trimmed.to_string()
            }
        } else if let Some(arr) = content.as_array() {
            let mut parts = Vec::new();
            for b in arr {
                if b.get("type").and_then(|v| v.as_str()) == Some("text") {
                    if let Some(tx) = b.get("text").and_then(|v| v.as_str()) {
                        let tt = tx.trim();
                        if !tt.is_empty() && tt != "[Request interrupted by user]" {
                            parts.push(tt.to_string());
                        }
                    }
                }
            }
            parts.join("\n\n")
        } else {
            String::new()
        };

        if text.is_empty() {
            continue;
        }
        if let Some(last) = msgs.last_mut() {
            if last.role == t {
                last.text.push_str("\n\n");
                last.text.push_str(&text);
                continue;
            }
        }
        msgs.push(CleanMessage {
            role: t.to_string(),
            text,
            ts_sec,
            ts_str: if ts_str.is_empty() {
                Utc::now().to_rfc3339()
            } else {
                ts_str
            },
        });
    }
    Ok((meta.title, msgs))
}

/// Extract clean user/assistant conversation turns from an Antigravity .db file.
pub fn extract_agy_turns(id_or_prefix: &str) -> Result<(String, String, Vec<CleanMessage>)> {
    let (id, db_path) = agy::resolve_db_path(id_or_prefix)?;
    let sum_db = agy::agy_root()?.join("conversation_summaries.db");
    let mut title = id.chars().take(8).collect::<String>();
    let mut ws_uri = String::new();
    if sum_db.exists() {
        if let Ok(sc) = Connection::open_with_flags(&sum_db, OpenFlags::SQLITE_OPEN_READ_ONLY) {
            if let Ok((t, w)) = sc.query_row(
                "SELECT title, workspace_uris FROM conversation_summaries WHERE conversation_id=?1",
                params![id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            ) {
                if !t.trim().is_empty() {
                    title = t.trim().to_string();
                }
                if let Some(u) = w.split('"').find(|s| s.starts_with("file://")) {
                    ws_uri = u.to_string();
                }
            }
        }
    }

    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare(
        "SELECT step_type, metadata, step_payload FROM steps WHERE step_type IN (14, 15) ORDER BY idx",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, Option<Vec<u8>>>(1)?,
            r.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    let mut msgs: Vec<CleanMessage> = Vec::new();
    for r in rows.flatten() {
        let (st, meta_opt, payload) = r;
        // Skip steps that were written by session-slim itself to prevent echo loops
        if let Some(ref mb) = meta_opt {
            if mb.windows(6).any(|w| w == b"sync_-") {
                continue;
            }
        }
        let Ok(fields) = pb::parse_message(&payload) else {
            continue;
        };
        let (role, text) = if st == 14 {
            let t = pb::get_bytes(&fields, 19)
                .and_then(|b| pb::parse_message(b).ok())
                .and_then(|f19| pb::get_bytes(&f19, 2).map(|b| String::from_utf8_lossy(b).to_string()))
                .unwrap_or_default();
            ("user", t)
        } else {
            let t = pb::get_bytes(&fields, 20)
                .and_then(|b| pb::parse_message(b).ok())
                .and_then(|f20| {
                    pb::get_bytes(&f20, 1)
                        .or_else(|| pb::get_bytes(&f20, 8))
                        .map(|b| String::from_utf8_lossy(b).to_string())
                })
                .unwrap_or_default();
            ("assistant", t)
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(last) = msgs.last_mut() {
            if last.role == role {
                last.text.push_str("\n\n");
                last.text.push_str(trimmed);
                continue;
            }
        }
        msgs.push(CleanMessage {
            role: role.to_string(),
            text: trimmed.to_string(),
            ts_sec: now_sec(),
            ts_str: Utc::now().to_rfc3339(),
        });
    }
    Ok((title, ws_uri, msgs))
}

fn encode_timestamp(sec: u64) -> Vec<u8> {
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 0, value: PbValue::Varint(sec) },
        PbField { field_num: 2, wire_type: 0, value: PbValue::Varint(0) },
    ])
}

fn encode_step_ref(traj_id: &str, step_idx: u64, gen_idx: u64, cascade_id: &str) -> Vec<u8> {
    let mut f = vec![PbField {
        field_num: 1,
        wire_type: 2,
        value: PbValue::Bytes(traj_id.as_bytes().to_vec()),
    }];
    if step_idx > 0 {
        f.push(PbField {
            field_num: 2,
            wire_type: 0,
            value: PbValue::Varint(step_idx),
        });
    }
    if gen_idx > 0 {
        f.push(PbField {
            field_num: 3,
            wire_type: 0,
            value: PbValue::Varint(gen_idx),
        });
    }
    f.push(PbField {
        field_num: 4,
        wire_type: 2,
        value: PbValue::Bytes(cascade_id.as_bytes().to_vec()),
    });
    pb::encode_message(&f)
}

fn encode_step_meta(
    ts_sec: u64,
    role_code: u64,
    exec_id: &str,
    traj_id: &str,
    step_idx: u64,
    gen_idx: u64,
    cascade_id: &str,
    req_id: &str,
) -> Vec<u8> {
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(encode_timestamp(ts_sec)) },
        PbField { field_num: 3, wire_type: 0, value: PbValue::Varint(role_code) },
        PbField { field_num: 12, wire_type: 2, value: PbValue::Bytes(exec_id.as_bytes().to_vec()) },
        PbField {
            field_num: 20,
            wire_type: 2,
            value: PbValue::Bytes(encode_step_ref(traj_id, step_idx, gen_idx, cascade_id)),
        },
        PbField { field_num: 35, wire_type: 2, value: PbValue::Bytes(req_id.as_bytes().to_vec()) },
    ])
}

fn encode_user_payload(meta: &[u8], text: &str) -> Vec<u8> {
    let f3 = pb::encode_message(&[PbField {
        field_num: 1,
        wire_type: 2,
        value: PbValue::Bytes(text.as_bytes().to_vec()),
    }]);
    let f19 = pb::encode_message(&[
        PbField { field_num: 2, wire_type: 2, value: PbValue::Bytes(text.as_bytes().to_vec()) },
        PbField { field_num: 3, wire_type: 2, value: PbValue::Bytes(f3) },
    ]);
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 0, value: PbValue::Varint(14) },
        PbField { field_num: 4, wire_type: 0, value: PbValue::Varint(3) },
        PbField { field_num: 5, wire_type: 2, value: PbValue::Bytes(meta.to_vec()) },
        PbField { field_num: 19, wire_type: 2, value: PbValue::Bytes(f19) },
    ])
}

fn encode_assistant_payload(meta: &[u8], text: &str, req_id: &str) -> Vec<u8> {
    let f20 = pb::encode_message(&[
        PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(text.as_bytes().to_vec()) },
        PbField { field_num: 6, wire_type: 2, value: PbValue::Bytes(req_id.as_bytes().to_vec()) },
        PbField { field_num: 8, wire_type: 2, value: PbValue::Bytes(text.as_bytes().to_vec()) },
        PbField { field_num: 12, wire_type: 0, value: PbValue::Varint(2) },
        PbField { field_num: 15, wire_type: 2, value: PbValue::Bytes(req_id.as_bytes().to_vec()) },
    ]);
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 0, value: PbValue::Varint(15) },
        PbField { field_num: 4, wire_type: 0, value: PbValue::Varint(3) },
        PbField { field_num: 5, wire_type: 2, value: PbValue::Bytes(meta.to_vec()) },
        PbField { field_num: 20, wire_type: 2, value: PbValue::Bytes(f20) },
    ])
}

fn encode_gen_metadata(exec_id: &str) -> Vec<u8> {
    let f1_chat_model = pb::encode_message(&[
        PbField { field_num: 3, wire_type: 0, value: PbValue::Varint(1557) },
        PbField {
            field_num: 19,
            wire_type: 2,
            value: PbValue::Bytes(b"gemini-4-helium".to_vec()),
        },
        PbField {
            field_num: 21,
            wire_type: 2,
            value: PbValue::Bytes(b"Gemini Helium (Medium)".to_vec()),
        },
    ]);
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(f1_chat_model) },
        PbField { field_num: 4, wire_type: 2, value: PbValue::Bytes(exec_id.as_bytes().to_vec()) },
    ])
}

fn encode_executor_metadata(gen_count: u64, end_step_idx: u64, exec_id: &str) -> Vec<u8> {
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 0, value: PbValue::Varint(4) },
        PbField { field_num: 2, wire_type: 0, value: PbValue::Varint(gen_count) },
        PbField { field_num: 3, wire_type: 0, value: PbValue::Varint(end_step_idx) },
        PbField { field_num: 9, wire_type: 2, value: PbValue::Bytes(exec_id.as_bytes().to_vec()) },
    ])
}

fn encode_traj_meta_blob(uri: &str, pid: &str, cascade_id: &str) -> Vec<u8> {
    let ws = pb::encode_message(&[
        PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(uri.as_bytes().to_vec()) },
        PbField { field_num: 2, wire_type: 2, value: PbValue::Bytes(uri.as_bytes().to_vec()) },
    ]);
    pb::encode_message(&[
        PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(ws) },
        PbField { field_num: 2, wire_type: 2, value: PbValue::Bytes(encode_timestamp(now_sec())) },
        PbField { field_num: 6, wire_type: 2, value: PbValue::Bytes(cascade_id.as_bytes().to_vec()) },
        PbField { field_num: 7, wire_type: 2, value: PbValue::Bytes(uri.as_bytes().to_vec()) },
        PbField { field_num: 18, wire_type: 2, value: PbValue::Bytes(pid.as_bytes().to_vec()) },
    ])
}

fn init_agy_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA page_size = 32768;
         PRAGMA auto_vacuum = INCREMENTAL;
         PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS `trajectory_meta` (`trajectory_id` text,`cascade_id` text,`trajectory_type` integer,`source` integer,PRIMARY KEY (`trajectory_id`));
         CREATE TABLE IF NOT EXISTS `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL DEFAULT 0,`has_subtrajectory` numeric NOT NULL DEFAULT false,`metadata` blob,`error_details` blob,`permissions` blob,`task_details` blob,`render_info` blob,`step_payload` blob,`step_format` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`));
         CREATE INDEX IF NOT EXISTS `idx_steps_status` ON `steps`(`status`);
         CREATE INDEX IF NOT EXISTS `idx_steps_step_type` ON `steps`(`step_type`);
         CREATE TABLE IF NOT EXISTS `gen_metadata` (`idx` integer,`data` blob,`size` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`));
         CREATE TABLE IF NOT EXISTS `executor_metadata` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));
         CREATE TABLE IF NOT EXISTS `parent_references` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));
         CREATE TABLE IF NOT EXISTS `trajectory_metadata_blob` (`id` text DEFAULT \"main\",`data` blob,PRIMARY KEY (`id`));
         CREATE TABLE IF NOT EXISTS `battle_mode_infos` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));
         PRAGMA user_version = 1;",
    )?;
    Ok(())
}

/// Sync a Claude Code .jsonl session into an Antigravity .db conversation (creates or updates mirror DB).
pub fn sync_cc_to_agy(cc_path: &Path, target_project_id: Option<&str>, target_ws_uri: Option<&str>) -> Result<Value> {
    let (title, turns) = extract_cc_turns(cc_path)?;
    if turns.is_empty() {
        bail!("源 Claude Code 会话中没有可同步的干净对话文本");
    }
    let cc_id = cc_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("cc")
        .to_string();
    let agy_id = det_uuid(&format!("cc2agy:{cc_id}"));
    let traj_id = det_uuid(&format!("traj:{agy_id}"));

    // Infer workspace URI & project_id from Claude Code cwd if not passed
    let proj_dir = cc_path
        .parent()
        .and_then(|d| d.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let inferred_cwd = cc::list_projects()
        .ok()
        .and_then(|ps| ps.into_iter().find(|(d, _)| d == &proj_dir).map(|(_, c)| c))
        .unwrap_or_else(|| {
            crate::platform::home_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    let ws_uri = target_ws_uri
        .map(|s| s.to_string())
        .unwrap_or_else(|| crate::platform::path_to_file_uri(&inferred_cwd));
    let project_id = if let Some(pid) = target_project_id {
        pid.to_string()
    } else {
        ensure_agy_project_for_uri(&ws_uri)?
    };

    let sum_db = agy::agy_root()?.join("conversation_summaries.db");
    let db_path = agy::agy_root()?.join("conversations").join(format!("{agy_id}.db"));
    let mut conn = Connection::open(&db_path)?;
    init_agy_schema(&conn)?;

    {
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM trajectory_meta", [])?;
        tx.execute("DELETE FROM steps", [])?;
        tx.execute("DELETE FROM gen_metadata", [])?;
        tx.execute("DELETE FROM executor_metadata", [])?;
        tx.execute("DELETE FROM trajectory_metadata_blob", [])?;

        tx.execute(
            "INSERT INTO trajectory_meta (trajectory_id, cascade_id, trajectory_type, source) VALUES (?1, ?2, 4, 1)",
            params![traj_id, agy_id],
        )?;
        tx.execute(
            "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?1)",
            params![encode_traj_meta_blob(&ws_uri, &project_id, &agy_id)],
        )?;

        let mut step_idx = 0u64;
        let mut gen_idx = 0u64;
        let mut exec_idx = 0u64;
        let mut current_exec_id = det_uuid(&format!("exec:{agy_id}:0"));
        let mut current_exec_gens = 0u64;
        let mut last_user_idx = 0i64;

        for (i, m) in turns.iter().enumerate() {
            let req_id = det_uuid(&format!("req:{agy_id}:{i}"));
            if m.role == "user" {
                if i > 0 && current_exec_gens > 0 {
                    tx.execute(
                        "INSERT INTO executor_metadata (idx, data) VALUES (?1, ?2)",
                        params![exec_idx as i64, encode_executor_metadata(current_exec_gens, step_idx - 1, &current_exec_id)],
                    )?;
                    exec_idx += 1;
                    current_exec_id = det_uuid(&format!("exec:{agy_id}:{exec_idx}"));
                    current_exec_gens = 0;
                }
                last_user_idx = step_idx as i64;
                let meta = encode_step_meta(m.ts_sec, 4, &current_exec_id, &traj_id, step_idx, gen_idx, &agy_id, &req_id);
                let payload = encode_user_payload(&meta, &m.text);
                tx.execute(
                    "INSERT INTO steps (idx, step_type, status, has_subtrajectory, metadata, step_payload, step_format) VALUES (?1, 14, 3, 0, ?2, ?3, 0)",
                    params![step_idx as i64, meta, payload],
                )?;
                step_idx += 1;
            } else {
                let meta = encode_step_meta(m.ts_sec, 2, &current_exec_id, &traj_id, step_idx, gen_idx, &agy_id, &req_id);
                let payload = encode_assistant_payload(&meta, &m.text, &req_id);
                tx.execute(
                    "INSERT INTO steps (idx, step_type, status, has_subtrajectory, metadata, step_payload, step_format) VALUES (?1, 15, 3, 0, ?2, ?3, 0)",
                    params![step_idx as i64, meta, payload],
                )?;
                tx.execute(
                    "INSERT INTO gen_metadata (idx, data, size) VALUES (?1, ?2, 0)",
                    params![gen_idx as i64, encode_gen_metadata(&current_exec_id)],
                )?;
                gen_idx += 1;
                current_exec_gens += 1;
                step_idx += 1;
            }
        }
        if step_idx > 0 {
            tx.execute(
                "INSERT INTO executor_metadata (idx, data) VALUES (?1, ?2)",
                params![exec_idx as i64, encode_executor_metadata(current_exec_gens, step_idx - 1, &current_exec_id)],
            )?;
        }
        tx.commit()?;

        // Register/update in conversation_summaries.db so Antigravity lists it directly
        if sum_db.exists() {
            let sync_title = if title.starts_with("[CC]") {
                title.clone()
            } else {
                format!("[CC] {title}")
            };
            let ws_json = serde_json::to_string(&vec![ws_uri.clone()])?;
            let now_rfc = Utc::now().format("%Y-%m-%d %H:%M:%S%.6f+00:00").to_string();
            let traj_meta = encode_traj_meta_blob(&ws_uri, &project_id, &agy_id);
            let ws_msg = pb::encode_message(&[
                PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(ws_uri.as_bytes().to_vec()) },
                PbField { field_num: 2, wire_type: 2, value: PbValue::Bytes(ws_uri.as_bytes().to_vec()) },
            ]);
            let raw_summary = pb::encode_message(&[
                PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(sync_title.as_bytes().to_vec()) },
                PbField { field_num: 3, wire_type: 2, value: PbValue::Bytes(encode_timestamp(now_sec())) },
                PbField { field_num: 4, wire_type: 2, value: PbValue::Bytes(det_uuid(&format!("sum:{agy_id}")).as_bytes().to_vec()) },
                PbField { field_num: 7, wire_type: 2, value: PbValue::Bytes(encode_timestamp(now_sec())) },
                PbField { field_num: 9, wire_type: 2, value: PbValue::Bytes(ws_msg) },
                PbField { field_num: 17, wire_type: 2, value: PbValue::Bytes(traj_meta) },
            ]);
            let sc = Connection::open(&sum_db)?;
            sc.execute(
                "INSERT INTO conversation_summaries (conversation_id, title, preview, step_count, last_modified_time, workspace_uris, status, source, project_id, agent_name, parent_conversation_id, nesting_depth, battle_id, winning_conversation_id, not_fully_idle, killed, last_user_input_time, last_user_input_step_index, app_data_dir, raw_summary, group_id)
                 VALUES (?1, ?2, ?2, ?3, ?4, ?5, 'CASCADE_RUN_STATUS_IDLE', '', ?6, '', '', 0, '', '', 0, 0, ?4, ?7, 'antigravity', ?8, '')
                 ON CONFLICT(conversation_id) DO UPDATE SET
                   title=excluded.title, preview=excluded.preview, step_count=excluded.step_count,
                   last_modified_time=excluded.last_modified_time, workspace_uris=excluded.workspace_uris,
                   project_id=excluded.project_id, last_user_input_time=excluded.last_user_input_time,
                   last_user_input_step_index=excluded.last_user_input_step_index, raw_summary=excluded.raw_summary",
                params![agy_id, sync_title, step_idx as i64, now_rfc, ws_json, project_id, last_user_idx, raw_summary],
            )?;
            let _ = upsert_agyhub_summary_pb(&agy_id, &raw_summary);
        }

        // Persist sync link with initial hashes + skip echoing any already-synced records
        let hashes: Vec<String> = turns.iter().map(|m| msg_hash(&m.role, &m.text)).collect();
        record_link(&cc_path.to_string_lossy(), &agy_id, turns.len(), &hashes)?;

        Ok(json!({
            "ok": true,
            "direction": "cc->agy",
            "agy_id": agy_id,
            "db_path": db_path.to_string_lossy(),
            "synced_turns": turns.len(),
            "title": format!("[CC] {title}"),
        }))
    }
}

/// Sync an Antigravity .db conversation into a Claude Code .jsonl session (creates or updates mirror JSONL).
pub fn sync_agy_to_cc(agy_id_or_prefix: &str) -> Result<Value> {
    let (agy_id, _) = agy::resolve_db_path(agy_id_or_prefix)?;
    let (title, ws_uri, turns) = extract_agy_turns(&agy_id)?;
    if turns.is_empty() {
        bail!("源 Antigravity 会话中没有可同步的干净对话文本");
    }
    let cwd = if ws_uri.is_empty() {
        crate::platform::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        crate::platform::file_uri_to_path(&ws_uri)
    };
    let enc_dir = crate::platform::encode_cc_project_dir(&cwd);
    let cc_dir = cc::claude_projects_dir()?.join(enc_dir);
    fs::create_dir_all(&cc_dir)?;
    let cc_id = det_uuid(&format!("agy2cc:{agy_id}"));
    let cc_path = cc_dir.join(format!("{cc_id}.jsonl"));

    let sync_title = if title.starts_with("[AGY]") {
        title.clone()
    } else {
        format!("[AGY] {title}")
    };

    let tmp = cc_path.with_extension("jsonl.tmp");
    {
        let mut w = BufWriter::new(File::create(&tmp)?);
        let mut prev_uuid: Option<String> = None;
        for (i, m) in turns.iter().enumerate() {
            let u = det_uuid(&format!("msg:{cc_id}:{i}"));
            let rec = if m.role == "user" {
                json!({
                    "parentUuid": prev_uuid,
                    "isSidechain": false,
                    "type": "user",
                    "uuid": u,
                    "timestamp": m.ts_str,
                    "sessionId": cc_id,
                    "cwd": cwd,
                    "message": { "role": "user", "content": m.text },
                })
            } else {
                json!({
                    "parentUuid": prev_uuid,
                    "isSidechain": false,
                    "type": "assistant",
                    "uuid": u,
                    "timestamp": m.ts_str,
                    "sessionId": cc_id,
                    "cwd": cwd,
                    "message": {
                        "id": format!("msg_{}", &u[..12]),
                        "role": "assistant",
                        "content": [{ "type": "text", "text": m.text }],
                    },
                })
            };
            serde_json::to_writer(&mut w, &rec)?;
            w.write_all(b"\n")?;
            prev_uuid = Some(u);
        }
        serde_json::to_writer(&mut w, &json!({ "type": "ai-title", "aiTitle": sync_title, "sessionId": cc_id }))?;
        w.write_all(b"\n")?;
        w.flush()?;
    }
    fs::rename(&tmp, &cc_path)?;
    let hashes: Vec<String> = turns.iter().map(|m| msg_hash(&m.role, &m.text)).collect();
    record_link(&cc_path.to_string_lossy(), &agy_id, turns.len(), &hashes)?;

    Ok(json!({
        "ok": true,
        "direction": "agy->cc",
        "cc_path": cc_path.to_string_lossy(),
        "cc_id": cc_id,
        "synced_turns": turns.len(),
        "title": sync_title,
    }))
}

fn record_link(cc_path: &str, agy_id: &str, turn_count: usize, seen_hashes: &[String]) -> Result<()> {
    let mut v = load_links();
    let capped: Vec<String> = if seen_hashes.len() > 2000 {
        seen_hashes[seen_hashes.len() - 2000..].to_vec()
    } else {
        seen_hashes.to_vec()
    };
    let entry = json!({
        "cc_path": cc_path,
        "agy_id": agy_id,
        "turns": turn_count,
        "seen_hashes": capped,
        "updated_at": Utc::now().to_rfc3339(),
    });
    if let Some(a) = v["links"].as_array_mut() {
        if let Some(existing) = a.iter_mut().find(|x| {
            x["cc_path"].as_str() == Some(cc_path) && x["agy_id"].as_str() == Some(agy_id)
        }) {
            *existing = entry;
        } else {
            a.push(entry);
        }
    } else {
        v = json!({ "links": [entry] });
    }
    save_links(&v)
}

/// Append new messages from Antigravity to Claude Code .jsonl without touching existing history.
fn append_to_cc(cc_path: &Path, msgs: &[CleanMessage]) -> Result<usize> {
    if msgs.is_empty() || !cc_path.exists() {
        return Ok(0);
    }
    let content = fs::read_to_string(cc_path)?;
    let mut last_uuid: Option<String> = None;
    let mut session_id = cc_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let mut cwd = crate::platform::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    for line in content.lines().rev() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(o) = serde_json::from_str::<Value>(line) {
            if last_uuid.is_none() {
                if let Some(u) = o.get("uuid").and_then(|v| v.as_str()) {
                    last_uuid = Some(u.to_string());
                }
            }
            if let Some(sid) = o.get("sessionId").and_then(|v| v.as_str()) {
                session_id = sid.to_string();
            }
            if let Some(c) = o.get("cwd").and_then(|v| v.as_str()) {
                cwd = c.to_string();
                if last_uuid.is_some() {
                    break;
                }
            }
        }
    }

    let mut file = fs::OpenOptions::new().append(true).open(cc_path)?;
    let mut added = 0usize;
    for (i, m) in msgs.iter().enumerate() {
        let u = det_uuid(&format!("sync_a2c:{session_id}:{}:{i}", now_sec()));
        let rec = if m.role == "user" {
            json!({
                "parentUuid": last_uuid,
                "isSidechain": false,
                "syncedFrom": "session-slim",
                "type": "user",
                "uuid": u,
                "timestamp": m.ts_str,
                "sessionId": session_id,
                "cwd": cwd,
                "message": { "role": "user", "content": m.text },
            })
        } else {
            json!({
                "parentUuid": last_uuid,
                "isSidechain": false,
                "syncedFrom": "session-slim",
                "type": "assistant",
                "uuid": u,
                "timestamp": m.ts_str,
                "sessionId": session_id,
                "cwd": cwd,
                "message": {
                    "id": format!("msg_{}", &u[..12]),
                    "role": "assistant",
                    "content": [{ "type": "text", "text": m.text }],
                },
            })
        };
        serde_json::to_writer(&mut file, &rec)?;
        file.write_all(b"\n")?;
        last_uuid = Some(u);
        added += 1;
    }
    file.flush()?;
    Ok(added)
}

/// Incrementally append new messages from Claude Code to an existing Antigravity .db.
fn append_to_agy(agy_id: &str, msgs: &[CleanMessage]) -> Result<usize> {
    if msgs.is_empty() {
        return Ok(0);
    }
    let (_, db_path) = agy::resolve_db_path(agy_id)?;
    let mut conn = Connection::open(&db_path)?;
    let traj_id: String = conn
        .query_row("SELECT trajectory_id FROM trajectory_meta LIMIT 1", [], |r| r.get(0))
        .unwrap_or_else(|_| det_uuid(&format!("traj:{agy_id}")));
    let next_step: i64 = conn
        .query_row("SELECT COALESCE(MAX(idx), -1) + 1 FROM steps", [], |r| r.get(0))?;
    let next_gen: i64 = conn
        .query_row("SELECT COALESCE(MAX(idx), -1) + 1 FROM gen_metadata", [], |r| r.get(0))?;
    let next_exec: i64 = conn
        .query_row("SELECT COALESCE(MAX(idx), -1) + 1 FROM executor_metadata", [], |r| r.get(0))?;

    let mut step_idx = next_step as u64;
    let mut gen_idx = next_gen as u64;
    let exec_idx = next_exec as u64;
    let exec_id = det_uuid(&format!("exec:{agy_id}:{exec_idx}:{}", now_sec()));
    let mut exec_gens = 0u64;
    let mut last_user_idx = -1i64;

    let tx = conn.transaction()?;
    for (i, m) in msgs.iter().enumerate() {
        let req_id = format!("sync_-{}", det_uuid(&format!("req_inc:{agy_id}:{step_idx}:{i}")));
        if m.role == "user" {
            last_user_idx = step_idx as i64;
            let meta = encode_step_meta(m.ts_sec, 4, &exec_id, &traj_id, step_idx, gen_idx, agy_id, &req_id);
            let payload = encode_user_payload(&meta, &m.text);
            tx.execute(
                "INSERT INTO steps (idx, step_type, status, has_subtrajectory, metadata, step_payload, step_format) VALUES (?1, 14, 3, 0, ?2, ?3, 0)",
                params![step_idx as i64, meta, payload],
            )?;
            step_idx += 1;
        } else {
            let meta = encode_step_meta(m.ts_sec, 2, &exec_id, &traj_id, step_idx, gen_idx, agy_id, &req_id);
            let payload = encode_assistant_payload(&meta, &m.text, &req_id);
            tx.execute(
                "INSERT INTO steps (idx, step_type, status, has_subtrajectory, metadata, step_payload, step_format) VALUES (?1, 15, 3, 0, ?2, ?3, 0)",
                params![step_idx as i64, meta, payload],
            )?;
            tx.execute(
                "INSERT INTO gen_metadata (idx, data, size) VALUES (?1, ?2, 0)",
                params![gen_idx as i64, encode_gen_metadata(&exec_id)],
            )?;
            gen_idx += 1;
            exec_gens += 1;
            step_idx += 1;
        }
    }
    if step_idx > next_step as u64 {
        tx.execute(
            "INSERT INTO executor_metadata (idx, data) VALUES (?1, ?2)",
            params![exec_idx as i64, encode_executor_metadata(exec_gens, step_idx - 1, &exec_id)],
        )?;
    }
    tx.commit()?;

    let sum_db = agy::agy_root()?.join("conversation_summaries.db");
    if sum_db.exists() {
        let now_rfc = Utc::now().format("%Y-%m-%d %H:%M:%S%.6f+00:00").to_string();
        if let Ok(sc) = Connection::open(&sum_db) {
            if last_user_idx >= 0 {
                let _ = sc.execute(
                    "UPDATE conversation_summaries SET step_count=?1, last_modified_time=?2, last_user_input_time=?2, last_user_input_step_index=?3 WHERE conversation_id=?4",
                    params![step_idx as i64, now_rfc, last_user_idx, agy_id],
                );
            } else {
                let _ = sc.execute(
                    "UPDATE conversation_summaries SET step_count=?1, last_modified_time=?2 WHERE conversation_id=?3",
                    params![step_idx as i64, now_rfc, agy_id],
                );
            }
        }
    }
    Ok(msgs.len())
}

fn file_sig(path: &Path) -> (u64, u64) {
    let Ok(m) = fs::metadata(path) else { return (0, 0) };
    let mt = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    (m.len(), mt)
}

/// Continuously watch all linked CC <-> AGY session pairs and incrementally sync new clean messages.
pub fn watch_links(interval_ms: u64) -> Result<()> {
    eprintln!("[watch] SessionSlim bidirectional sync started (interval={interval_ms}ms)");
    let mut last_sigs: HashMap<String, ((u64, u64), (u64, u64), (u64, u64))> = HashMap::new();

    loop {
        let mut links_val = load_links();
        let mut changed_links_file = false;
        if let Some(arr) = links_val["links"].as_array_mut() {
            for link in arr.iter_mut() {
                let Some(cc_str) = link["cc_path"].as_str().map(|s| s.to_string()) else {
                    continue;
                };
                let Some(agy_id) = link["agy_id"].as_str().map(|s| s.to_string()) else {
                    continue;
                };
                let cc_path = PathBuf::from(&cc_str);
                let agy_db = agy::agy_root()?.join("conversations").join(format!("{agy_id}.db"));
                let agy_wal = PathBuf::from(format!("{}-wal", agy_db.display()));
                let sig = (file_sig(&cc_path), file_sig(&agy_db), file_sig(&agy_wal));
                let key = format!("{cc_str}::{agy_id}");

                if let Some(prev) = last_sigs.get(&key) {
                    if *prev == sig {
                        continue;
                    }
                }
                last_sigs.insert(key.clone(), sig);

                let mut seen: HashSet<String> = link["seen_hashes"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();

                // Check new messages in CC -> AGY
                if cc_path.exists() {
                    if let Ok((_, cc_turns)) = extract_cc_turns(&cc_path) {
                        let new_for_agy: Vec<CleanMessage> = cc_turns
                            .into_iter()
                            .filter(|m| !seen.contains(&msg_hash(&m.role, &m.text)))
                            .collect();
                        if !new_for_agy.is_empty() && agy_db.exists() {
                            if let Ok(n) = append_to_agy(&agy_id, &new_for_agy) {
                                for m in &new_for_agy {
                                    seen.insert(msg_hash(&m.role, &m.text));
                                }
                                eprintln!("[watch] CC -> AGY (+{n}) {agy_id}");
                                changed_links_file = true;
                            }
                        }
                    }
                }

                // Check new messages in AGY -> CC
                if agy_db.exists() {
                    if let Ok((_, _, agy_turns)) = extract_agy_turns(&agy_id) {
                        let new_for_cc: Vec<CleanMessage> = agy_turns
                            .into_iter()
                            .filter(|m| !seen.contains(&msg_hash(&m.role, &m.text)))
                            .collect();
                        if !new_for_cc.is_empty() && cc_path.exists() {
                            if let Ok(n) = append_to_cc(&cc_path, &new_for_cc) {
                                for m in &new_for_cc {
                                    seen.insert(msg_hash(&m.role, &m.text));
                                }
                                eprintln!("[watch] AGY -> CC (+{n}) {}", cc_path.display());
                                changed_links_file = true;
                            }
                        }
                    }
                }

                if changed_links_file {
                    let mut v: Vec<String> = seen.into_iter().collect();
                    if v.len() > 2000 {
                        v.truncate(2000);
                    }
                    link["seen_hashes"] = json!(v);
                    link["updated_at"] = json!(Utc::now().to_rfc3339());
                    // Refresh sigs so our own write doesn't trigger an immediate re-scan
                    let new_sig = (file_sig(&cc_path), file_sig(&agy_db), file_sig(&agy_wal));
                    last_sigs.insert(key, new_sig);
                }
            }
        }
        if changed_links_file {
            let _ = save_links(&links_val);
        }
        std::thread::sleep(std::time::Duration::from_millis(interval_ms));
    }
}

/// Find an existing Antigravity project matching `ws_uri` in `~/.gemini/config/projects/*.json`,
/// or automatically create one so the synced conversation appears under its own project folder.
fn ensure_agy_project_for_uri(ws_uri: &str) -> Result<String> {
    let home = crate::platform::home_dir()?;
    let proj_dir = home.join(".gemini").join("config").join("projects");
    fs::create_dir_all(&proj_dir)?;

    if let Ok(rd) = fs::read_dir(&proj_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&p) {
                if let Ok(v) = serde_json::from_str::<Value>(&content) {
                    let pid = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                    if pid.is_empty() || pid == "default-cli-project" {
                        continue;
                    }
                    if content.contains(ws_uri) {
                        return Ok(pid.to_string());
                    }
                }
            }
        }
    }

    let proj_name = ws_uri
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("project")
        .to_string();
    let new_pid = det_uuid(&format!("agy-project:{ws_uri}"));
    let obj = json!({
        "id": new_pid,
        "name": proj_name,
        "projectResources": {
            "resources": [
                { "folderUri": ws_uri }
            ]
        },
        "permissionGrants": {
            "v2Migrated": true
        },
        "settings": {},
        "isWorkspaceOnly": false
    });
    let out_path = proj_dir.join(format!("{new_pid}.json"));
    fs::write(&out_path, serde_json::to_string_pretty(&obj)?)?;
    Ok(new_pid)
}

/// Upsert a (conversation_id -> raw_summary) entry into `~/.gemini/antigravity/agyhub_summaries_proto.pb`.
fn upsert_agyhub_summary_pb(agy_id: &str, raw_summary: &[u8]) -> Result<()> {
    let pb_path = agy::agy_root()?.join("agyhub_summaries_proto.pb");
    let mut kept_entries: Vec<PbField> = Vec::new();
    if pb_path.exists() {
        let orig = fs::read(&pb_path)?;
        if let Ok(fields) = pb::parse_message(&orig) {
            for f in fields {
                if f.field_num == 1 {
                    if let PbValue::Bytes(ref b) = f.value {
                        if let Ok(inner) = pb::parse_message(b) {
                            if let Some(cid) = pb::get_bytes(&inner, 1) {
                                if cid == agy_id.as_bytes() {
                                    continue;
                                }
                            }
                        }
                    }
                }
                kept_entries.push(f);
            }
        }
    }
    let entry_bytes = pb::encode_message(&[
        PbField { field_num: 1, wire_type: 2, value: PbValue::Bytes(agy_id.as_bytes().to_vec()) },
        PbField { field_num: 2, wire_type: 2, value: PbValue::Bytes(raw_summary.to_vec()) },
    ]);
    kept_entries.push(PbField {
        field_num: 1,
        wire_type: 2,
        value: PbValue::Bytes(entry_bytes),
    });
    let out = pb::encode_message(&kept_entries);
    let tmp = pb_path.with_extension("pb.tmp");
    fs::write(&tmp, out)?;
    fs::rename(&tmp, &pb_path)?;
    Ok(())
}

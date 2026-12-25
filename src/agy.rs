use crate::pb;
use anyhow::{bail, Result};
use chrono::Local;
use clap::{Args, Subcommand};
use rusqlite::{params, Connection, OpenFlags};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Subcommand, Debug)]
pub enum AgyCmd {
    /// List Antigravity conversations with DB size, step count, errors, and scratch size
    List,
    /// Inspect turns and steps inside an Antigravity conversation
    Inspect(InspectArgs),
    /// Roll back tail steps/turns of a stuck conversation (safest, no mid-index renumbering)
    Rollback(RollbackArgs),
    /// Prune error steps (step_type=17) or specific step ranges and renumber all indices
    Prune(PruneArgs),
}

#[derive(Args, Debug)]
pub struct InspectArgs {
    /// Conversation UUID (or prefix)
    pub id: String,
    /// Show only error/safety-blocked steps (step_type=17)
    #[arg(long)]
    pub only_errors: bool,
    /// Step index range, e.g. 100-140
    #[arg(long)]
    pub range: Option<String>,
    /// Show execution turns summary (executor_metadata)
    #[arg(long)]
    pub turns: bool,
}

#[derive(Args, Debug)]
pub struct RollbackArgs {
    /// Conversation UUID (or prefix)
    pub id: String,
    /// Keep steps 0..=N and drop everything after N
    #[arg(long, conflicts_with = "drop_last_turns")]
    pub to_step: Option<i64>,
    /// Drop the last N execution turns (from executor_metadata)
    #[arg(long)]
    pub drop_last_turns: Option<usize>,
    /// Preview without modifying DB
    #[arg(long)]
    pub dry_run: bool,
    /// Proceed even if Antigravity has the DB open or WAL is non-empty
    #[arg(long)]
    pub force: bool,
    /// Skip .bak backup
    #[arg(long)]
    pub no_backup: bool,
}

#[derive(Args, Debug)]
pub struct PruneArgs {
    /// Conversation UUID (or prefix)
    pub id: String,
    /// Drop all error/safety-block steps (step_type=17)
    #[arg(long)]
    pub drop_errors: bool,
    /// Drop specific step indices/ranges, e.g. "12-18,45,100-120"
    #[arg(long)]
    pub drop_steps: Option<String>,
    /// Preview without modifying DB
    #[arg(long)]
    pub dry_run: bool,
    /// Proceed even if Antigravity has the DB open or WAL is non-empty
    #[arg(long)]
    pub force: bool,
    /// Skip .bak backup
    #[arg(long)]
    pub no_backup: bool,
}

pub fn run(cmd: AgyCmd) -> Result<()> {
    match cmd {
        AgyCmd::List => list_conversations(),
        AgyCmd::Inspect(args) => inspect_conversation(args),
        AgyCmd::Rollback(args) => rollback_conversation(args),
        AgyCmd::Prune(args) => prune_conversation(args),
    }
}

pub fn agy_root() -> Result<PathBuf> {
    let home = crate::platform::home_dir()?;
    Ok(home.join(".gemini").join("antigravity"))
}

pub fn resolve_db_path(id_or_prefix: &str) -> Result<(String, PathBuf)> {
    let p = PathBuf::from(id_or_prefix);
    if p.exists() && p.is_file() {
        let id = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        return Ok((id, p));
    }
    let conv_dir = agy_root()?.join("conversations");
    let mut matches = Vec::new();
    for entry in fs::read_dir(&conv_dir)? {
        let entry = entry?;
        let ep = entry.path();
        if ep.is_file() && ep.extension().and_then(|s| s.to_str()) == Some("db") {
            let stem = ep.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem == id_or_prefix {
                return Ok((stem.to_string(), ep));
            }
            if stem.starts_with(id_or_prefix) {
                matches.push((stem.to_string(), ep));
            }
        }
    }
    match matches.len() {
        0 => bail!("No conversation DB matching '{id_or_prefix}'"),
        1 => Ok(matches.into_iter().next().unwrap()),
        n => bail!("Ambiguous prefix '{id_or_prefix}' matched {n} DBs"),
    }
}

fn step_type_name(st: i64) -> &'static str {
    match st {
        14 => "USER_INPUT",
        15 => "PLANNER_RESP",
        17 => "ERROR_MSG",
        23 => "CHECKPOINT",
        101 => "AGENT_MSG",
        132 => "TOOL_STEP",
        _ => "OTHER",
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(rd) = fs::read_dir(path) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    total
}

fn check_db_safe_to_write(db_path: &Path, force: bool) -> Result<()> {
    if force {
        return Ok(());
    }
    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    if wal_path.exists() && fs::metadata(&wal_path)?.len() > 0 {
        bail!(
            "Active WAL file detected ({}). Close Antigravity or that conversation first (or pass --force).",
            wal_path.display()
        );
    }
    #[cfg(unix)]
    {
        let out = Command::new("lsof").arg(db_path).output();
        if let Ok(o) = out {
            if o.status.success() && !o.stdout.is_empty() {
                bail!(
                    "DB is currently open by another process:\n{}\nClose Antigravity first (or pass --force).",
                    String::from_utf8_lossy(&o.stdout)
                );
            }
        }
    }
    #[cfg(windows)]
    {
        if crate::platform::is_antigravity_running() {
            bail!("Antigravity appears to be running. Close Antigravity first (or pass --force).");
        }
    }
    Ok(())
}

fn backup_db(db_path: &Path) -> Result<PathBuf> {
    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let bak = db_path.with_file_name(format!(
        "{}.bak.{}",
        db_path.file_name().unwrap().to_string_lossy(),
        ts
    ));
    fs::copy(db_path, &bak)?;
    Ok(bak)
}

fn list_conversations() -> Result<()> {
    let root = agy_root()?;
    let conv_dir = root.join("conversations");
    let brain_dir = root.join("brain");
    let sum_db = root.join("conversation_summaries.db");

    let mut titles: HashMap<String, String> = HashMap::new();
    if sum_db.exists() {
        if let Ok(conn) = Connection::open_with_flags(&sum_db, OpenFlags::SQLITE_OPEN_READ_ONLY) {
            if let Ok(mut stmt) =
                conn.prepare("SELECT conversation_id, title FROM conversation_summaries")
            {
                let rows = stmt
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                for row in rows.flatten() {
                    titles.insert(row.0, row.1);
                }
            }
        }
    }

    let mut dbs: Vec<(String, PathBuf, u64)> = Vec::new();
    for entry in fs::read_dir(&conv_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("db") {
            let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let sz = fs::metadata(&p)?.len();
            dbs.push((id, p, sz));
        }
    }
    dbs.sort_by(|a, b| b.2.cmp(&a.2));

    println!(
        "{:<10} {:>8} {:>7} {:>5} {:>9}  {}",
        "ID_PREFIX", "DB_SIZE", "STEPS", "ERRS", "SCRATCH", "TITLE"
    );
    println!("{}", "-".repeat(82));

    for (id, path, sz) in dbs {
        let (steps, errs) = if let Ok(conn) =
            Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        {
            let s: i64 = conn
                .query_row("SELECT COUNT(*) FROM steps", [], |r| r.get(0))
                .unwrap_or(0);
            let e: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM steps WHERE step_type=17",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            (s, e)
        } else {
            (0, 0)
        };
        let scratch_sz = dir_size_bytes(&brain_dir.join(&id).join("scratch"));
        let title = titles
            .get(&id)
            .map(|s| s.chars().take(36).collect::<String>())
            .unwrap_or_default();
        println!(
            "{:<10} {:>6.1}MB {:>7} {:>5} {:>7.1}MB  {}",
            &id[..id.len().min(8)],
            sz as f64 / (1024.0 * 1024.0),
            steps,
            errs,
            scratch_sz as f64 / (1024.0 * 1024.0),
            title
        );
    }
    Ok(())
}

fn inspect_conversation(args: InspectArgs) -> Result<()> {
    let (id, path) = resolve_db_path(&args.id)?;
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    println!("Conversation: {id}");

    if args.turns {
        let mut stmt = conn.prepare("SELECT idx, data FROM executor_metadata ORDER BY idx")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        println!("{:>5} {:>8} {:>10}  {}", "TURN", "GEN_CNT", "END_STEP", "EXECUTION_ID");
        for row in rows {
            let (idx, data) = row?;
            let fields = pb::parse_message(&data)?;
            let gen_cnt = pb::get_varint(&fields, 2).unwrap_or(0);
            let end_step = pb::get_varint(&fields, 3).unwrap_or(0);
            let eid = pb::get_bytes(&fields, 9)
                .map(|b| String::from_utf8_lossy(b).to_string())
                .unwrap_or_default();
            println!("{:>5} {:>8} {:>10}  {}", idx, gen_cnt, end_step, eid);
        }
        return Ok(());
    }

    let (min_idx, max_idx) = if let Some(ref rng) = args.range {
        let parts: Vec<&str> = rng.split('-').collect();
        if parts.len() == 2 {
            (parts[0].parse::<i64>()?, parts[1].parse::<i64>()?)
        } else {
            let v = rng.parse::<i64>()?;
            (v, v)
        }
    } else {
        (0, i64::MAX)
    };

    let sql = if args.only_errors {
        "SELECT idx, step_type, status, length(step_payload), step_payload FROM steps WHERE step_type=17 ORDER BY idx"
    } else {
        "SELECT idx, step_type, status, length(step_payload), step_payload FROM steps WHERE idx BETWEEN ?1 AND ?2 ORDER BY idx"
    };

    let mut stmt = conn.prepare(sql)?;
    let mut rows = if args.only_errors {
        stmt.query([])?
    } else {
        stmt.query(params![min_idx, max_idx])?
    };

    println!("{:>6} {:<13} {:>4} {:>8}  {}", "IDX", "TYPE", "ST", "SIZE", "PREVIEW");
    while let Some(r) = rows.next()? {
        let idx: i64 = r.get(0)?;
        let st: i64 = r.get(1)?;
        let status: i64 = r.get(2)?;
        let len: Option<i64> = r.get(3)?;
        let payload: Option<Vec<u8>> = r.get(4)?;
        let snippets = payload
            .as_deref()
            .map(|b| pb::extract_printable_snippets(b, 8, 2))
            .unwrap_or_default();
        let preview = snippets.join(" | ");
        let preview_short: String = preview.chars().take(90).collect();
        println!(
            "{:>6} {:<13} {:>4} {:>6.1}KB  {}",
            idx,
            step_type_name(st),
            status,
            len.unwrap_or(0) as f64 / 1024.0,
            preview_short
        );
    }
    Ok(())
}

pub fn rollback_conversation(args: RollbackArgs) -> Result<()> {
    let (id, path) = resolve_db_path(&args.id)?;
    if args.to_step.is_none() && args.drop_last_turns.is_none() {
        bail!("Specify either --to-step <IDX> or --drop-last-turns <N>");
    }
    if !args.dry_run {
        check_db_safe_to_write(&path, args.force)?;
    }

    let conn_ro = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let total_steps: i64 = conn_ro.query_row("SELECT COUNT(*) FROM steps", [], |r| r.get(0))?;
    let max_step: i64 = conn_ro
        .query_row("SELECT COALESCE(MAX(idx), -1) FROM steps", [], |r| r.get(0))?;

    let keep_max_step = if let Some(s) = args.to_step {
        s
    } else {
        let drop_n = args.drop_last_turns.unwrap();
        let mut stmt = conn_ro.prepare("SELECT idx, data FROM executor_metadata ORDER BY idx")?;
        let raw_turns: Vec<(i64, Vec<u8>)> = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut turns = Vec::with_capacity(raw_turns.len());
        for (idx, data) in raw_turns {
            let f = pb::parse_message(&data)?;
            let end_step = pb::get_varint(&f, 3).unwrap_or(0);
            turns.push((idx, end_step));
        }
        if drop_n >= turns.len() {
            bail!(
                "Cannot drop {drop_n} turns; conversation only has {} turns",
                turns.len()
            );
        }
        turns[turns.len() - 1 - drop_n].1 as i64
    };

    if keep_max_step < 0 || keep_max_step >= max_step {
        bail!("Invalid keep_max_step={keep_max_step} (current max_step={max_step})");
    }

    let keep_steps_cnt: i64 = conn_ro.query_row(
        "SELECT COUNT(*) FROM steps WHERE idx <= ?1",
        params![keep_max_step],
        |r| r.get(0),
    )?;
    let keep_gen_cnt: i64 = conn_ro.query_row(
        "SELECT COUNT(*) FROM steps WHERE idx <= ?1 AND step_type = 15",
        params![keep_max_step],
        |r| r.get(0),
    )?;
    let last_user_idx: i64 = conn_ro
        .query_row(
            "SELECT COALESCE(MAX(idx), -1) FROM steps WHERE idx <= ?1 AND step_type IN (14, 101)",
            params![keep_max_step],
            |r| r.get(0),
        )
        .unwrap_or(-1);

    eprintln!(
        "Rollback plan for {id}:\n  steps: {total_steps} -> {keep_steps_cnt} (keep 0..={keep_max_step}, drop {})\n  gen_metadata kept: {keep_gen_cnt}",
        total_steps - keep_steps_cnt
    );
    if args.dry_run {
        return Ok(());
    }
    drop(conn_ro);

    if !args.no_backup {
        let bak = backup_db(&path)?;
        eprintln!("Backup created: {}", bak.display());
    }

    let orig_bytes = fs::metadata(&path)?.len();
    let mut conn = Connection::open(&path)?;
    {
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM steps WHERE idx > ?1", params![keep_max_step])?;
        tx.execute(
            "DELETE FROM gen_metadata WHERE idx >= ?1",
            params![keep_gen_cnt],
        )?;

        // Update or drop executor_metadata rows beyond keep_max_step
        let mut exec_updates: Vec<(i64, Vec<u8>, bool)> = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT idx, data FROM executor_metadata ORDER BY idx")?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
            for r in rows {
                let (eidx, data) = r?;
                let mut f = pb::parse_message(&data)?;
                let end_step = pb::get_varint(&f, 3).unwrap_or(0) as i64;
                if end_step <= keep_max_step {
                    continue;
                }
                let eid = pb::get_bytes(&f, 9).unwrap_or(&[]).to_vec();
                // Count remaining steps for this execution_id
                let mut s_stmt = tx.prepare(
                    "SELECT idx, step_type, metadata FROM steps WHERE idx <= ?1 ORDER BY idx",
                )?;
                let mut max_s = -1i64;
                let mut gen_c = 0u64;
                let mut srows = s_stmt.query(params![keep_max_step])?;
                while let Some(sr) = srows.next()? {
                    let sidx: i64 = sr.get(0)?;
                    let st: i64 = sr.get(1)?;
                    let meta: Option<Vec<u8>> = sr.get(2)?;
                    if let Some(mb) = meta {
                        if !eid.is_empty() && mb.windows(eid.len()).any(|w| w == eid.as_slice()) {
                            max_s = sidx;
                            if st == 15 {
                                gen_c += 1;
                            }
                        }
                    }
                }
                if max_s < 0 {
                    exec_updates.push((eidx, Vec::new(), true));
                } else {
                    pb::set_varint(&mut f, 2, gen_c, false);
                    pb::set_varint(&mut f, 3, max_s as u64, false);
                    exec_updates.push((eidx, pb::encode_message(&f), false));
                }
            }
        }
        for (eidx, new_data, delete) in exec_updates {
            if delete {
                tx.execute("DELETE FROM executor_metadata WHERE idx = ?1", params![eidx])?;
            } else {
                tx.execute(
                    "UPDATE executor_metadata SET data = ?1 WHERE idx = ?2",
                    params![new_data, eidx],
                )?;
            }
        }

        // Prune parent_references beyond keep_max_step
        let mut del_prefs = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT idx, data FROM parent_references")?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
            for r in rows {
                let (pidx, data) = r?;
                let f = pb::parse_message(&data)?;
                let step_ref = pb::get_varint(&f, 2).unwrap_or(0) as i64;
                if step_ref > keep_max_step {
                    del_prefs.push(pidx);
                }
            }
        }
        for pidx in del_prefs {
            tx.execute("DELETE FROM parent_references WHERE idx = ?1", params![pidx])?;
        }

        tx.commit()?;
    }
    conn.execute_batch("VACUUM;")?;
    verify_db_invariants(&conn)?;
    drop(conn);

    update_summaries_db(&id, keep_steps_cnt, last_user_idx)?;
    let new_bytes = fs::metadata(&path)?.len();
    eprintln!(
        "[OK] Rolled back {id}: {:.2}MB -> {:.2}MB",
        orig_bytes as f64 / (1024.0 * 1024.0),
        new_bytes as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

fn parse_step_ranges(spec: &str) -> Result<BTreeSet<i64>> {
    let mut set = BTreeSet::new();
    for part in spec.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            let start: i64 = a.trim().parse()?;
            let end: i64 = b.trim().parse()?;
            if end < start {
                bail!("Invalid range {p}");
            }
            for x in start..=end {
                set.insert(x);
            }
        } else {
            set.insert(p.parse::<i64>()?);
        }
    }
    Ok(set)
}

fn patch_step_meta_bytes(buf: &[u8], new_step_idx: u64, new_gen_idx: u64) -> Result<Vec<u8>> {
    let mut fields = pb::parse_message(buf)?;
    let mut f20 = if let Some(b) = pb::get_bytes(&fields, 20) {
        pb::parse_message(b)?
    } else {
        Vec::new()
    };
    pb::set_varint(&mut f20, 2, new_step_idx, true);
    pb::set_varint(&mut f20, 3, new_gen_idx, true);
    pb::set_bytes(&mut fields, 20, pb::encode_message(&f20));
    Ok(pb::encode_message(&fields))
}

fn patch_step_payload_bytes(buf: &[u8], new_step_idx: u64, new_gen_idx: u64) -> Result<Vec<u8>> {
    let mut fields = pb::parse_message(buf)?;
    if let Some(f5_bytes) = pb::get_bytes(&fields, 5).map(|b| b.to_vec()) {
        let patched_f5 = patch_step_meta_bytes(&f5_bytes, new_step_idx, new_gen_idx)?;
        pb::set_bytes(&mut fields, 5, patched_f5);
    }
    Ok(pb::encode_message(&fields))
}

#[derive(Clone)]
struct StepRow {
    old_idx: i64,
    step_type: i64,
    status: i64,
    has_subtrajectory: i64,
    metadata: Option<Vec<u8>>,
    error_details: Option<Vec<u8>>,
    permissions: Option<Vec<u8>>,
    task_details: Option<Vec<u8>>,
    render_info: Option<Vec<u8>>,
    step_payload: Option<Vec<u8>>,
    step_format: i64,
}

pub fn prune_conversation(args: PruneArgs) -> Result<()> {
    let (id, path) = resolve_db_path(&args.id)?;
    if !args.drop_errors && args.drop_steps.is_none() {
        bail!("Specify --drop-errors and/or --drop-steps <RANGES>");
    }
    if !args.dry_run {
        check_db_safe_to_write(&path, args.force)?;
    }

    let mut drop_set = if let Some(ref spec) = args.drop_steps {
        parse_step_ranges(spec)?
    } else {
        BTreeSet::new()
    };

    let conn_ro = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut steps: Vec<StepRow> = Vec::new();
    {
        let mut stmt = conn_ro.prepare(
            "SELECT idx, step_type, status, has_subtrajectory, metadata, error_details, permissions, task_details, render_info, step_payload, step_format FROM steps ORDER BY idx",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(StepRow {
                old_idx: r.get(0)?,
                step_type: r.get(1)?,
                status: r.get(2)?,
                has_subtrajectory: r.get(3)?,
                metadata: r.get(4)?,
                error_details: r.get(5)?,
                permissions: r.get(6)?,
                task_details: r.get(7)?,
                render_info: r.get(8)?,
                step_payload: r.get(9)?,
                step_format: r.get(10)?,
            })
        })?;
        for r in rows {
            let row = r?;
            if args.drop_errors && row.step_type == 17 {
                drop_set.insert(row.old_idx);
            }
            steps.push(row);
        }
    }

    let gen_rows: Vec<(i64, Vec<u8>, i64)> = {
        let mut stmt = conn_ro.prepare("SELECT idx, data, size FROM gen_metadata ORDER BY idx")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let exec_rows: Vec<(i64, Vec<u8>)> = {
        let mut stmt = conn_ro.prepare("SELECT idx, data FROM executor_metadata ORDER BY idx")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let pref_rows: Vec<(i64, Vec<u8>)> = {
        let mut stmt = conn_ro.prepare("SELECT idx, data FROM parent_references ORDER BY idx")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    drop(conn_ro);

    let drop_count = steps.iter().filter(|s| drop_set.contains(&s.old_idx)).count();
    if drop_count == 0 {
        eprintln!("No matching steps to drop in {id}.");
        return Ok(());
    }
    let keep_count = steps.len() - drop_count;
    eprintln!(
        "Prune plan for {id}:\n  steps: {} -> {} (dropping {drop_count} steps)",
        steps.len(),
        keep_count
    );
    if args.dry_run {
        return Ok(());
    }

    if !args.no_backup {
        let bak = backup_db(&path)?;
        eprintln!("Backup created: {}", bak.display());
    }

    // Build old_step_idx -> new_step_idx and map step_type=15 -> old_gen_idx
    let mut old_gen_cursor = 0usize;
    let mut kept_steps: Vec<(i64, StepRow)> = Vec::with_capacity(keep_count);
    let mut kept_gens: Vec<(i64, Vec<u8>, i64)> = Vec::new();
    let mut old_to_new_step: HashMap<i64, i64> = HashMap::new();
    let mut current_new_gen_idx = 0u64;
    let mut last_user_idx = -1i64;

    // Track per-execution_id stats: eid -> (gen_count, max_new_step_idx)
    let mut exec_stats: HashMap<Vec<u8>, (u64, i64)> = HashMap::new();

    for mut s in steps {
        let maybe_old_gen = if s.step_type == 15 {
            let g = old_gen_cursor;
            old_gen_cursor += 1;
            Some(g)
        } else {
            None
        };

        if drop_set.contains(&s.old_idx) {
            continue;
        }

        let new_step_idx = kept_steps.len() as i64;
        old_to_new_step.insert(s.old_idx, new_step_idx);
        if s.step_type == 14 || s.step_type == 101 {
            last_user_idx = new_step_idx;
        }

        let step_gen_val = if let Some(og) = maybe_old_gen {
            let new_g = kept_gens.len() as i64;
            if let Some((_, data, sz)) = gen_rows.get(og) {
                kept_gens.push((new_g, data.clone(), *sz));
            }
            current_new_gen_idx = new_g as u64;
            current_new_gen_idx
        } else {
            current_new_gen_idx
        };

        // Extract execution_id from metadata before patching
        if let Some(ref mb) = s.metadata {
            if let Ok(mf) = pb::parse_message(mb) {
                if let Some(eid) = pb::get_bytes(&mf, 12) {
                    let entry = exec_stats.entry(eid.to_vec()).or_insert((0, new_step_idx));
                    if s.step_type == 15 {
                        entry.0 += 1;
                    }
                    entry.1 = new_step_idx;
                }
            }
            s.metadata = Some(patch_step_meta_bytes(mb, new_step_idx as u64, step_gen_val)?);
        }
        if let Some(ref pb_bytes) = s.step_payload {
            s.step_payload = Some(patch_step_payload_bytes(
                pb_bytes,
                new_step_idx as u64,
                step_gen_val,
            )?);
        }

        kept_steps.push((new_step_idx, s));
    }

    // Reindex executor_metadata
    let mut kept_execs: Vec<(i64, Vec<u8>)> = Vec::new();
    for (_, data) in exec_rows {
        let mut f = pb::parse_message(&data)?;
        let eid = pb::get_bytes(&f, 9).unwrap_or(&[]).to_vec();
        if let Some(&(gen_cnt, end_step)) = exec_stats.get(&eid) {
            pb::set_varint(&mut f, 2, gen_cnt, false);
            pb::set_varint(&mut f, 3, end_step as u64, false);
            let new_idx = kept_execs.len() as i64;
            kept_execs.push((new_idx, pb::encode_message(&f)));
        }
    }

    // Reindex parent_references
    let mut kept_prefs: Vec<(i64, Vec<u8>)> = Vec::new();
    for (_, data) in pref_rows {
        let mut f = pb::parse_message(&data)?;
        let old_ref = pb::get_varint(&f, 2).unwrap_or(0) as i64;
        if let Some(&new_ref) = old_to_new_step.get(&old_ref) {
            pb::set_varint(&mut f, 2, new_ref as u64, true);
            let new_idx = kept_prefs.len() as i64;
            kept_prefs.push((new_idx, pb::encode_message(&f)));
        }
    }

    let orig_bytes = fs::metadata(&path)?.len();
    let mut conn = Connection::open(&path)?;
    {
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM steps", [])?;
        tx.execute("DELETE FROM gen_metadata", [])?;
        tx.execute("DELETE FROM executor_metadata", [])?;
        tx.execute("DELETE FROM parent_references", [])?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO steps (idx, step_type, status, has_subtrajectory, metadata, error_details, permissions, task_details, render_info, step_payload, step_format) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            )?;
            for (new_idx, s) in &kept_steps {
                stmt.execute(params![
                    new_idx,
                    s.step_type,
                    s.status,
                    s.has_subtrajectory,
                    s.metadata,
                    s.error_details,
                    s.permissions,
                    s.task_details,
                    s.render_info,
                    s.step_payload,
                    s.step_format
                ])?;
            }
        }
        {
            let mut stmt = tx.prepare("INSERT INTO gen_metadata (idx, data, size) VALUES (?1,?2,?3)")?;
            for (idx, data, sz) in &kept_gens {
                stmt.execute(params![idx, data, sz])?;
            }
        }
        {
            let mut stmt = tx.prepare("INSERT INTO executor_metadata (idx, data) VALUES (?1,?2)")?;
            for (idx, data) in &kept_execs {
                stmt.execute(params![idx, data])?;
            }
        }
        {
            let mut stmt = tx.prepare("INSERT INTO parent_references (idx, data) VALUES (?1,?2)")?;
            for (idx, data) in &kept_prefs {
                stmt.execute(params![idx, data])?;
            }
        }
        tx.commit()?;
    }
    conn.execute_batch("VACUUM;")?;
    verify_db_invariants(&conn)?;
    drop(conn);

    update_summaries_db(&id, kept_steps.len() as i64, last_user_idx)?;
    let new_bytes = fs::metadata(&path)?.len();
    eprintln!(
        "[OK] Pruned {id}: steps {} -> {}, {:.2}MB -> {:.2}MB",
        kept_steps.len() + drop_count,
        kept_steps.len(),
        orig_bytes as f64 / (1024.0 * 1024.0),
        new_bytes as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

fn verify_db_invariants(conn: &Connection) -> Result<()> {
    for tbl in ["steps", "gen_metadata", "executor_metadata", "parent_references"] {
        let (cnt, min_i, max_i): (i64, Option<i64>, Option<i64>) = conn.query_row(
            &format!("SELECT COUNT(*), MIN(idx), MAX(idx) FROM `{tbl}`"),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if cnt > 0 && (min_i != Some(0) || max_i != Some(cnt - 1)) {
            bail!("Non-contiguous idx in {tbl}: cnt={cnt}, min={min_i:?}, max={max_i:?}");
        }
    }
    let s15: i64 =
        conn.query_row("SELECT COUNT(*) FROM steps WHERE step_type=15", [], |r| r.get(0))?;
    let gm: i64 = conn.query_row("SELECT COUNT(*) FROM gen_metadata", [], |r| r.get(0))?;
    if s15 != gm {
        bail!("Invariant mismatch: step_type=15 count ({s15}) != gen_metadata count ({gm})");
    }
    Ok(())
}

fn update_summaries_db(conv_id: &str, step_count: i64, last_user_idx: i64) -> Result<()> {
    let sum_db = agy_root()?.join("conversation_summaries.db");
    if !sum_db.exists() {
        return Ok(());
    }
    if let Ok(conn) = Connection::open(&sum_db) {
        let _ = conn.execute(
            "UPDATE conversation_summaries SET step_count = ?1, last_user_input_step_index = ?2 WHERE conversation_id = ?3",
            params![step_count, last_user_idx, conv_id],
        );
    }
    Ok(())
}

pub fn list_sessions_json() -> Result<serde_json::Value> {
    let root = agy_root()?;
    let conv_dir = root.join("conversations");
    let brain_dir = root.join("brain");
    let sum_db = root.join("conversation_summaries.db");

    let mut raw_meta: HashMap<String, (String, String, String, String, i64, String)> = HashMap::new();
    let mut raw_titles: HashMap<String, String> = HashMap::new();
    if sum_db.exists() {
        if let Ok(conn) = Connection::open_with_flags(&sum_db, OpenFlags::SQLITE_OPEN_READ_ONLY) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT conversation_id, title, agent_name, preview, workspace_uris, nesting_depth, parent_conversation_id, project_id FROM conversation_summaries",
            ) {
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                    ))
                })?;
                for row in rows.flatten() {
                    let (id, title, agent, preview, ws, depth, parent_id, proj_id) = row;
                    let display_title = if !title.trim().is_empty() {
                        title.trim().to_string()
                    } else if !preview.trim().is_empty() {
                        preview.trim().replace('\n', " ").chars().take(48).collect()
                    } else if !agent.trim().is_empty() {
                        format!("[{}] 子代理", agent.trim())
                    } else {
                        String::new()
                    };
                    if !display_title.is_empty() {
                        raw_titles.insert(id.clone(), display_title.clone());
                    }
                    let workspace = ws
                        .split('"')
                        .find(|s| s.starts_with("file://"))
                        .and_then(|u| u.trim_end_matches('/').rsplit('/').next())
                        .unwrap_or("")
                        .to_string();
                    raw_meta.insert(id, (display_title, agent, workspace, parent_id, depth, proj_id));
                }
            }
        }
    }

    let mut dbs: Vec<(String, PathBuf, u64)> = Vec::new();
    for entry in fs::read_dir(&conv_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("db") {
            let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let sz = fs::metadata(&p)?.len();
            dbs.push((id, p, sz));
        }
    }
    dbs.sort_by(|a, b| b.2.cmp(&a.2));

    let mut items = Vec::new();
    for (id, path, sz) in dbs {
        let (steps, errs, turns) = if let Ok(conn) =
            Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        {
            let s: i64 = conn
                .query_row("SELECT COUNT(*) FROM steps", [], |r| r.get(0))
                .unwrap_or(0);
            let e: i64 = conn
                .query_row("SELECT COUNT(*) FROM steps WHERE step_type=17", [], |r| r.get(0))
                .unwrap_or(0);
            let t: i64 = conn
                .query_row("SELECT COUNT(*) FROM executor_metadata", [], |r| r.get(0))
                .unwrap_or(0);
            (s, e, t)
        } else {
            (0, 0, 0)
        };
        let wal_path = PathBuf::from(format!("{}-wal", path.display()));
        let wal_active = wal_path.exists() && fs::metadata(&wal_path).map(|m| m.len() > 0).unwrap_or(false);
        let scratch_bytes = dir_size_bytes(&brain_dir.join(&id).join("scratch"));
        let (title, agent_name, workspace, parent_id, nesting_depth, project_id) = raw_meta
            .get(&id)
            .cloned()
            .unwrap_or_else(|| (String::new(), String::new(), String::new(), String::new(), 0, String::new()));
        let parent_title = if !parent_id.is_empty() {
            raw_titles
                .get(&parent_id)
                .cloned()
                .unwrap_or_else(|| parent_id.chars().take(8).collect())
        } else {
            String::new()
        };
        items.push(serde_json::json!({
            "id": id,
            "title": title,
            "agent_name": agent_name,
            "workspace": workspace,
            "project_id": project_id,
            "parent_id": parent_id,
            "parent_title": parent_title,
            "nesting_depth": nesting_depth,
            "size_bytes": sz,
            "steps": steps,
            "errors": errs,
            "turns": turns,
            "scratch_bytes": scratch_bytes,
            "wal_active": wal_active,
        }));
    }
    Ok(serde_json::json!({ "sessions": items }))
}

pub fn inspect_steps_json(
    id_or_prefix: &str,
    only_errors: bool,
    offset: i64,
    limit: i64,
) -> Result<serde_json::Value> {
    let (id, path) = resolve_db_path(id_or_prefix)?;
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let total_steps: i64 = conn.query_row("SELECT COUNT(*) FROM steps", [], |r| r.get(0))?;
    let total_errors: i64 = conn.query_row(
        "SELECT COUNT(*) FROM steps WHERE step_type=17",
        [],
        |r| r.get(0),
    )?;
    let mut turns_vec = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT idx, data FROM executor_metadata ORDER BY idx")?;
        let raw_turns: Vec<(i64, Vec<u8>)> = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (idx, data) in raw_turns {
            if let Ok(f) = pb::parse_message(&data) {
                let gen_cnt = pb::get_varint(&f, 2).unwrap_or(0);
                let end_step = pb::get_varint(&f, 3).unwrap_or(0);
                turns_vec.push(serde_json::json!({
                    "turn": idx,
                    "gen_cnt": gen_cnt,
                    "end_step": end_step,
                }));
            }
        }
    }

    let sql = if only_errors {
        "SELECT idx, step_type, status, length(step_payload), step_payload FROM steps WHERE step_type=17 ORDER BY idx LIMIT ?1 OFFSET ?2"
    } else {
        "SELECT idx, step_type, status, length(step_payload), step_payload FROM steps ORDER BY idx DESC LIMIT ?1 OFFSET ?2"
    };
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query(params![limit, offset])?;
    let mut steps_vec = Vec::new();
    while let Some(r) = rows.next()? {
        let idx: i64 = r.get(0)?;
        let st: i64 = r.get(1)?;
        let status: i64 = r.get(2)?;
        let len: Option<i64> = r.get(3)?;
        let payload: Option<Vec<u8>> = r.get(4)?;
        let snippets = payload
            .as_deref()
            .map(|b| pb::extract_printable_snippets(b, 8, 2))
            .unwrap_or_default();
        let preview: String = snippets.join(" | ").chars().take(180).collect();
        steps_vec.push(serde_json::json!({
            "idx": idx,
            "step_type": st,
            "type_name": step_type_name(st),
            "status": status,
            "bytes": len.unwrap_or(0),
            "is_error": st == 17,
            "preview": preview,
        }));
    }

    Ok(serde_json::json!({
        "id": id,
        "size_bytes": fs::metadata(&path)?.len(),
        "total_steps": total_steps,
        "total_errors": total_errors,
        "turns": turns_vec,
        "steps": steps_vec,
    }))
}

pub fn get_step_detail_json(id_or_prefix: &str, step_idx: i64) -> Result<serde_json::Value> {
    let (id, path) = resolve_db_path(id_or_prefix)?;
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let (st, status, meta, err_blob, payload): (
        i64,
        i64,
        Option<Vec<u8>>,
        Option<Vec<u8>>,
        Option<Vec<u8>>,
    ) = conn.query_row(
        "SELECT step_type, status, metadata, error_details, step_payload FROM steps WHERE idx = ?1",
        params![step_idx],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;

    let mut sections: Vec<serde_json::Value> = Vec::new();
    if let Some(ref eb) = err_blob {
        if !eb.is_empty() {
            let txt = pb::extract_printable_snippets(eb, 4, 40).join("\n");
            if !txt.is_empty() {
                sections.push(serde_json::json!({ "label": "错误详情 (error_details)", "text": txt, "is_error": true }));
            }
        }
    }
    if let Some(ref pb_bytes) = payload {
        let snippets = pb::extract_full_strings(pb_bytes, 4, 120);
        // Filter out pure metadata duplicates if very long, cap total displayed chars to 60k
        let mut combined = String::new();
        for s in snippets {
            if combined.len() + s.len() > 60_000 {
                combined.push_str("\n... [内容过长，已截断预览] ...");
                break;
            }
            if !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str(&s);
        }
        sections.push(serde_json::json!({
            "label": "步骤内容 (step_payload 提取文本)",
            "text": if combined.is_empty() { "(无可读文本内容)".to_string() } else { combined },
            "is_error": st == 17,
        }));
    }
    let meta_info = meta
        .as_deref()
        .and_then(|b| pb::parse_message(b).ok())
        .map(|fields| {
            let eid = pb::get_bytes(&fields, 12)
                .map(|b| String::from_utf8_lossy(b).to_string())
                .unwrap_or_default();
            let gen_idx = pb::get_bytes(&fields, 20)
                .and_then(|b| pb::parse_message(b).ok())
                .and_then(|f20| pb::get_varint(&f20, 3))
                .unwrap_or(0);
            serde_json::json!({ "execution_id": eid, "gen_idx": gen_idx })
        })
        .unwrap_or_else(|| serde_json::json!({}));

    Ok(serde_json::json!({
        "id": id,
        "idx": step_idx,
        "step_type": st,
        "type_name": step_type_name(st),
        "status": status,
        "bytes": payload.as_ref().map(|b| b.len()).unwrap_or(0),
        "meta": meta_info,
        "sections": sections,
    }))
}

pub fn list_projects_json() -> Result<serde_json::Value> {
    let sum_db = agy_root()?.join("conversation_summaries.db");
    let mut map: HashMap<String, (String, String, i64)> = HashMap::new();
    if sum_db.exists() {
        let conn = Connection::open_with_flags(&sum_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut stmt = conn.prepare(
            "SELECT project_id, workspace_uris, COUNT(*) FROM conversation_summaries WHERE project_id != '' GROUP BY project_id, workspace_uris ORDER BY COUNT(*) DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for r in rows.flatten() {
            let (pid, ws_json, cnt) = r;
            let uri = ws_json
                .split('"')
                .find(|s| s.starts_with("file://"))
                .unwrap_or("")
                .to_string();
            let name = uri
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(&pid)
                .to_string();
            let entry = map.entry(pid.clone()).or_insert_with(|| (name, uri, 0));
            entry.2 += cnt;
        }
    }
    let mut list: Vec<serde_json::Value> = map
        .into_iter()
        .map(|(pid, (name, uri, cnt))| {
            let label = if pid == "default-cli-project" {
                "default-cli-project (CLI 默认)".to_string()
            } else {
                name
            };
            serde_json::json!({
                "project_id": pid,
                "label": label,
                "workspace_uri": uri,
                "count": cnt,
            })
        })
        .collect();
    list.sort_by(|a, b| {
        b["count"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["count"].as_i64().unwrap_or(0))
    });
    Ok(serde_json::json!({ "projects": list }))
}

fn patch_ws_msg(bytes: &[u8], uri: &str) -> Result<Vec<u8>> {
    let mut f = pb::parse_message(bytes)?;
    pb::set_bytes(&mut f, 1, uri.as_bytes().to_vec());
    pb::set_bytes(&mut f, 2, uri.as_bytes().to_vec());
    Ok(pb::encode_message(&f))
}

fn patch_traj_meta_blob(bytes: &[u8], target_pid: &str, target_uri: &str) -> Result<Vec<u8>> {
    let mut f = pb::parse_message(bytes)?;
    if let Some(f1) = pb::get_bytes(&f, 1).map(|b| b.to_vec()) {
        if let Ok(nf1) = patch_ws_msg(&f1, target_uri) {
            pb::set_bytes(&mut f, 1, nf1);
        }
    }
    pb::set_bytes(&mut f, 7, target_uri.as_bytes().to_vec());
    pb::set_bytes(&mut f, 18, target_pid.as_bytes().to_vec());
    Ok(pb::encode_message(&f))
}

pub fn move_session_to_project(
    id_or_prefix: &str,
    target_pid: &str,
    target_uri: &str,
    force: bool,
) -> Result<usize> {
    let (root_id, root_db_path) = resolve_db_path(id_or_prefix)?;
    check_db_safe_to_write(&root_db_path, force)?;

    // Collect root + all descendant subagent conversation IDs from conversation_summaries.db
    let sum_db = agy_root()?.join("conversation_summaries.db");
    let mut ids_to_move: Vec<String> = vec![root_id.clone()];
    if sum_db.exists() {
        let conn = Connection::open_with_flags(&sum_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut cursor = 0usize;
        while cursor < ids_to_move.len() {
            let parent = ids_to_move[cursor].clone();
            cursor += 1;
            if let Ok(mut stmt) = conn.prepare(
                "SELECT conversation_id FROM conversation_summaries WHERE parent_conversation_id=?1",
            ) {
                let rows = stmt.query_map(params![parent], |r| r.get::<_, String>(0))?;
                for cid in rows.flatten() {
                    if !ids_to_move.contains(&cid) {
                        ids_to_move.push(cid);
                    }
                }
            }
        }
    }

    let ws_json = serde_json::to_string(&vec![target_uri])?;
    let mut moved_subagents = 0usize;

    for cid in &ids_to_move {
        // 1. Update trajectory_metadata_blob inside conversation .db if present
        if let Ok((_, db_path)) = resolve_db_path(cid) {
            if cid != &root_id {
                moved_subagents += 1;
                if let Err(e) = check_db_safe_to_write(&db_path, force) {
                    eprintln!("[WARN] skip subagent lock check for {cid}: {e}");
                }
            }
            let _ = backup_db(&db_path)?;
            let conn = Connection::open(&db_path)?;
            let blob: Option<Vec<u8>> = conn
                .query_row(
                    "SELECT data FROM trajectory_metadata_blob WHERE id='main'",
                    [],
                    |r| r.get(0),
                )
                .ok();
            if let Some(b) = blob {
                let patched = patch_traj_meta_blob(&b, target_pid, target_uri)?;
                conn.execute(
                    "UPDATE trajectory_metadata_blob SET data=?1 WHERE id='main'",
                    params![patched],
                )?;
            }
        }

        // 2. Update conversation_summaries.db
        if sum_db.exists() {
            let conn = Connection::open(&sum_db)?;
            let raw_opt: Option<Vec<u8>> = conn
                .query_row(
                    "SELECT raw_summary FROM conversation_summaries WHERE conversation_id=?1",
                    params![cid],
                    |r| r.get(0),
                )
                .ok()
                .flatten();
            if let Some(raw) = raw_opt {
                if let Ok(mut f) = pb::parse_message(&raw) {
                    if let Some(f9) = pb::get_bytes(&f, 9).map(|b| b.to_vec()) {
                        if let Ok(nf9) = patch_ws_msg(&f9, target_uri) {
                            pb::set_bytes(&mut f, 9, nf9);
                        }
                    }
                    if let Some(f17) = pb::get_bytes(&f, 17).map(|b| b.to_vec()) {
                        if let Ok(nf17) = patch_traj_meta_blob(&f17, target_pid, target_uri) {
                            pb::set_bytes(&mut f, 17, nf17);
                        }
                    }
                    let new_raw = pb::encode_message(&f);
                    conn.execute(
                        "UPDATE conversation_summaries SET project_id=?1, workspace_uris=?2, raw_summary=?3 WHERE conversation_id=?4",
                        params![target_pid, ws_json, new_raw, cid],
                    )?;
                } else {
                    conn.execute(
                        "UPDATE conversation_summaries SET project_id=?1, workspace_uris=?2 WHERE conversation_id=?3",
                        params![target_pid, ws_json, cid],
                    )?;
                }
            } else {
                conn.execute(
                    "UPDATE conversation_summaries SET project_id=?1, workspace_uris=?2 WHERE conversation_id=?3",
                    params![target_pid, ws_json, cid],
                )?;
            }
        }
    }
    Ok(moved_subagents)
}

pub fn clean_scratch(id_or_prefix: &str) -> Result<u64> {
    let (id, _) = resolve_db_path(id_or_prefix)?;
    let scratch = agy_root()?.join("brain").join(&id).join("scratch");
    if !scratch.exists() {
        return Ok(0);
    }
    let freed = dir_size_bytes(&scratch);
    fs::remove_dir_all(&scratch)?;
    fs::create_dir_all(&scratch)?;
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ranges_works() {
        let s = parse_step_ranges("1, 3-5, 10").unwrap();
        let v: Vec<i64> = s.into_iter().collect();
        assert_eq!(v, vec![1, 3, 4, 5, 10]);
    }
}

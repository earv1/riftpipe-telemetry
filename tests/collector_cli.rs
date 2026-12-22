//! `riftpipe-telemetry collector <init|status|run>` (and `telemetry collector ...` compat alias):
//! CLI integration tests.

use std::path::{Path, PathBuf};
use std::process::Command;

use riftpipe::sync::checkpoint::{write_checkpoint, CommittedOffset, ConsumerCheckpoint};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "riftpipe-telemetry-cli-{}-{tag}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap()
}

fn run_cli(cfg: &Path, args: &[&str]) -> (String, String, Option<i32>) {
    let out = Command::new(env!("CARGO_BIN_EXE_riftpipe-telemetry"))
        .args(args)
        .env("RIFTPIPE_CONFIG_DIR", cfg)
        .env("RIFTPIPE_KEYSTORE", "file")
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        out.status.code(),
    )
}

#[test]
fn top_level_help_and_unknown_subcommand() {
    let base = temp_dir("top-level");
    let cfg = base.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();

    for args in [
        &[][..],
        &["-h"][..],
        &["--help"][..],
        &["help"][..],
        &["collector", "--help"][..],
        &["telemetry", "--help"][..],
        &["telemetry", "collector", "--help"][..],
    ] {
        let (_, err, code) = run_cli(&cfg, args);
        assert_eq!(code, Some(0), "args={args:?}, stderr: {err}");
        assert!(err.contains("collector run"), "args={args:?}, stderr: {err}");
    }

    for args in [
        &["bogus"][..],
        &["collector", "bogus"][..],
        &["telemetry", "bogus"][..],
        &["telemetry", "collector", "bogus"][..],
    ] {
        let (_, err, code) = run_cli(&cfg, args);
        assert_eq!(code, Some(2), "args={args:?}, stderr: {err}");
        assert!(err.contains("unknown subcommand"), "args={args:?}, stderr: {err}");
    }

    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn collector_init_and_status_cli_canonical_and_compat_alias() {
    let base = temp_dir("init-status");
    let cfg = base.join("cfg");
    let collector_dir = base.join("collector");
    std::fs::create_dir_all(&cfg).unwrap();

    // 1. status on uninitialized dir -> non-zero exit (canonical form).
    let (_, err, code) = run_cli(
        &cfg,
        &["collector", "status", collector_dir.to_str().unwrap()],
    );
    assert_ne!(code, Some(0));
    assert!(err.contains("not initialized"), "stderr: {err}");

    // 2. init --invite --json -> creates Restricted host + invite link (canonical form).
    let (out, err, code) = run_cli(
        &cfg,
        &[
            "collector",
            "init",
            collector_dir.to_str().unwrap(),
            "--invite",
            "--ttl",
            "1h",
            "--by",
            "ops",
            "--json",
        ],
    );
    assert_eq!(code, Some(0), "stderr: {err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid json from init");
    let board_fp = v["boardFp"].as_str().expect("boardFp");
    let device_id = v["deviceId"].as_str().expect("deviceId");
    assert_eq!(board_fp.len(), 8);
    assert_eq!(device_id.len(), 64);
    let invite = v["inviteLink"].as_str().expect("inviteLink");
    assert!(invite.starts_with("inv1."), "invite: {invite}");

    // 3. Re-running init on the same dir via the `telemetry collector` compat alias is idempotent.
    let (out2, err2, code2) = run_cli(
        &cfg,
        &[
            "telemetry",
            "collector",
            "init",
            collector_dir.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(code2, Some(0), "stderr: {err2}");
    let v2: serde_json::Value = serde_json::from_str(&out2).expect("valid json from 2nd init");
    assert_eq!(v2["boardFp"].as_str(), Some(board_fp));
    assert_eq!(v2["deviceId"].as_str(), Some(device_id));
    assert!(v2["inviteLink"].is_null());

    // 4. Plant a valid WAL segment + checkpoint, then check `status --json` via both forms.
    let seg_dir = collector_dir.join("metrics/a1b2c3d4/deadbeef01234567");
    std::fs::create_dir_all(&seg_dir).unwrap();
    let wal_path = seg_dir.join("2026-12-20.0000.wal");
    std::fs::write(&wal_path, "dummy-wal-bytes").unwrap();

    let mut ckpt = ConsumerCheckpoint::new("collector-test", 1_700_000_000_000);
    ckpt.advance(
        "metrics/a1b2c3d4/deadbeef01234567/2026-12-20.0000.wal",
        CommittedOffset {
            frame_seq: Some(42),
            byte_offset: Some(15),
            prefix_hash: Some("00".repeat(32)),
            generation: 0,
            committed_at_ms: 1_700_000_000_000,
        },
        1_700_000_000_000,
    );
    write_checkpoint(&collector_dir, "checkpoints/aggregator.json", &ckpt).unwrap();

    for prefix in [&["collector"][..], &["telemetry", "collector"][..]] {
        let mut args = prefix.to_vec();
        args.extend(["status", collector_dir.to_str().unwrap(), "--json"]);
        let (st_out, st_err, st_code) = run_cli(&cfg, &args);
        assert_eq!(st_code, Some(0), "prefix={prefix:?}, stderr: {st_err}");
        let st: serde_json::Value = serde_json::from_str(&st_out).expect("valid json from status");
        assert_eq!(st["boardFp"].as_str(), Some(board_fp));
        assert_eq!(st["deviceId"].as_str(), Some(device_id));
        assert_eq!(st["running"].as_bool(), Some(false));
        assert_eq!(st["segments"].as_u64(), Some(1));
        assert_eq!(st["walBytes"].as_u64(), Some(15));
        assert_eq!(st["boards"].as_u64(), Some(1));
        assert_eq!(st["devices"].as_u64(), Some(1));
        assert_eq!(st["checkpointPresent"].as_bool(), Some(true));
        assert_eq!(st["checkpointPaths"].as_u64(), Some(1));
        assert_eq!(st["liveInvites"].as_u64(), Some(1));
        assert_eq!(st["authorizedMembers"].as_u64(), Some(1));
    }

    // 5. Human-readable status output works too.
    let (h_out, h_err, h_code) = run_cli(
        &cfg,
        &["collector", "status", collector_dir.to_str().unwrap()],
    );
    assert_eq!(h_code, Some(0), "stderr: {h_err}");
    assert!(h_out.contains(board_fp), "stdout: {h_out}");
    assert!(h_out.contains("1 (15 bytes)"), "stdout: {h_out}");

    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn collector_run_flag_validation() {
    let base = temp_dir("run-flags");
    let cfg = base.join("cfg");
    let collector_dir = base.join("collector");
    std::fs::create_dir_all(&cfg).unwrap();

    // 1. --help documents all collector flags and env var.
    let (_help_out, help_err, help_code) = run_cli(&cfg, &["collector", "--help"]);
    assert_eq!(help_code, Some(0), "stderr: {help_err}");
    for needle in [
        "--postgres",
        "--postgres-url",
        "--pg-schema",
        "--pg-table",
        "--auto-init",
        "--health-port",
        "RIFTPIPE_TELEMETRY_ALLOW_DEVICES",
    ] {
        assert!(
            help_err.contains(needle),
            "expected {needle:?} in --help output:\n{help_err}"
        );
    }

    // 2. Conflicting sink flags exit 2 (both canonical and compat alias).
    for args in [
        vec![
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--postgres",
            "--stdout",
        ],
        vec![
            "telemetry",
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--postgres-url",
            "postgres://u@localhost:5432/db?sslmode=disable",
            "--out",
            "/tmp/out.ndjson",
        ],
        vec![
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--stdout",
            "--out",
            "/tmp/out.ndjson",
        ],
        vec![
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--noop",
            "--stdout",
        ],
    ] {
        let (_, err, code) = run_cli(&cfg, &args);
        assert_eq!(code, Some(2), "expected exit 2 for {args:?}, stderr: {err}");
        assert!(
            err.contains("conflicting sink flags"),
            "unexpected stderr for {args:?}: {err}"
        );
    }

    // 3. Invalid --health-port exits 2.
    let (_, err, code) = run_cli(
        &cfg,
        &[
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--health-port",
            "not-a-port",
        ],
    );
    assert_eq!(code, Some(2));
    assert!(err.contains("--health-port"), "stderr: {err}");

    // 4. Invalid RIFTPIPE_TELEMETRY_ALLOW_DEVICES env var exits 2.
    let out = Command::new(env!("CARGO_BIN_EXE_riftpipe-telemetry"))
        .args(["collector", "run", collector_dir.to_str().unwrap()])
        .env("RIFTPIPE_CONFIG_DIR", &cfg)
        .env("RIFTPIPE_KEYSTORE", "file")
        .env("RIFTPIPE_TELEMETRY_ALLOW_DEVICES", "not-64-hex")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let env_err = String::from_utf8(out.stderr).unwrap();
    assert!(
        env_err.contains("RIFTPIPE_TELEMETRY_ALLOW_DEVICES"),
        "stderr: {env_err}"
    );

    // 5. Postgres sink validation is always compiled in.
    // Invalid schema identifier rejected with exit 2.
    let (_, err, code) = run_cli(
        &cfg,
        &[
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--postgres-url",
            "postgres://u@localhost:5432/db?sslmode=disable",
            "--pg-schema",
            "Bad-Schema!",
        ],
    );
    assert_eq!(code, Some(2), "stderr: {err}");
    assert!(err.contains("postgres identifier"), "stderr: {err}");

    // Unsupported sslmode=require rejected with exit 2 (also tested via compat alias).
    let (_, err, code) = run_cli(
        &cfg,
        &[
            "telemetry",
            "collector",
            "run",
            collector_dir.to_str().unwrap(),
            "--postgres-url",
            "postgres://u@localhost:5432/db?sslmode=require",
        ],
    );
    assert_eq!(code, Some(2), "stderr: {err}");
    assert!(err.contains("sslmode"), "stderr: {err}");

    let _ = std::fs::remove_dir_all(base);
}

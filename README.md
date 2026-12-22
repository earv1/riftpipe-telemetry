# riftpipe-telemetry

Dedicated telemetry collector binary and TimescaleDB/PostgreSQL sink for [riftpipe](https://github.com/earv1/riftpipe).

## CLI Usage

Canonical commands (a `telemetry collector ...` compatibility alias is also supported):

```sh
# Initialize a Restricted telemetry collector directory (optionally minting an inv1. invite)
riftpipe-telemetry collector init /data/collector --invite --ttl 24h --by ops --json

# Inspect collector status, WAL segments, and checkpoint progress
riftpipe-telemetry collector status /data/collector --json

# Run the collector with the PostgreSQL/TimescaleDB sink and HTTP health probe
riftpipe-telemetry collector run /data/collector \
  --auto-init \
  --postgres \
  --health-port 8080
```

Other sink options for `collector run`:

- `--postgres` — connect using `DATABASE_URL` or `PG*` environment variables
- `--postgres-url <url>` — explicit PostgreSQL connection URL
- `--pg-schema <name>` — target schema (default: `riftpipe`)
- `--pg-table <name>` — target table / hypertable (default: `telemetry_snapshots`)
- `--out <ndjson-path>` — append records as NDJSON to a file
- `--stdout` — print records as NDJSON to stdout
- `--noop` — drain checkpoints without writing records (default when no sink flag is set)

## Environment Variables

### Collector & Runtime
- `RIFTPIPE_CONFIG_DIR` — keystore and configuration directory (Docker default: `/data/config`)
- `RIFTPIPE_KEYSTORE` — keystore backend (`file` for headless/container deployments)
- `RIFTPIPE_PORTMAPPER` — set to `off` in container/cluster deployments
- `RIFTPIPE_TELEMETRY_ALLOW_DEVICES` — comma- or whitespace-separated list of 64-hex device IDs to auto-approve on invite requests
- `RUST_LOG` — tracing/log filter (Docker default: `info`)

### PostgreSQL / TimescaleDB Sink (`--postgres`)
- `DATABASE_URL` — optional libpq/postgres URL (takes precedence over `PG*` variables)
- `PGHOST`, `PGPORT`, `PGUSER`, `PGDATABASE`, `PGPASSWORD`, `PGSSLMODE` — standard libpq environment variables (note: compiled with `NoTls`, so `sslmode=require|verify-ca|verify-full` are rejected)

The sink ensures `<schema>.<table>` exists on startup and upserts batches transactionally (`ON CONFLICT (ts, board_fp, device_id, wal_path, writer, seq) DO NOTHING`), advancing `checkpoints/aggregator.json` only after a successful commit.

## Health Endpoints

When `--health-port <port>` is set (default `8080` in Docker), the collector serves:

- `GET /livez` — liveness probe (`200 OK`)
- `GET /readyz` — readiness probe (`200 OK` once the collector is running, `503` while starting/stopping)
- `GET /healthz` — JSON status summary (`200 OK` when ready)

## Docker

```sh
docker build -t riftpipe-telemetry:local .
docker run --rm riftpipe-telemetry:local --help
```

The container runs as `1000:1000` with `WORKDIR /data`, `VOLUME ["/data"]`, and `EXPOSE 8080`, defaulting to:

```sh
riftpipe-telemetry collector run /data/collector --auto-init --postgres --health-port 8080
```

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

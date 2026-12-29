<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="faultplaned/assets/nibblx-logo-white.png">
    <source media="(prefers-color-scheme: light)" srcset="faultplaned/assets/nibblx-logo-dark.png">
    <img alt="NIBBLX — OWN EVERY BIT." src="faultplaned/assets/nibblx-logo-dark.png" height="72">
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/click-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/click-light.png">
    <img alt="CLICK" src="assets/click-light.png" height="135">
  </picture>
  &nbsp;&nbsp;&nbsp;&nbsp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/drop-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/drop-light.png">
    <img alt="DROP" src="assets/drop-light.png" height="135">
  </picture>
  &nbsp;&nbsp;&nbsp;&nbsp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/done-fox-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/done-fox-light.png">
    <img alt="DONE" src="assets/done-fox-light.png" height="135">
  </picture>
</p>

<h1 align="center">NIBBLX FaultPlane Enterprise v4.2.0</h1>
<p align="center"><strong>Sovereign Multi-Tier Memory Fabric — Zero External Crate Dependencies</strong></p>

<p align="center">
  <a href="https://github.com/NIBBLX/nibblx-faultplane/actions/workflows/ci.yml"><img src="https://github.com/NIBBLX/nibblx-faultplane/actions/workflows/ci.yml/badge.svg" alt="NIBBLX FaultPlane CI"></a>
  <a href="https://github.com/NIBBLX/nibblx-faultplane/releases/tag/v4.2.0"><img src="https://img.shields.io/badge/release-v4.2.0-0ea5e9" alt="Release v4.2.0"></a>
  <img src="https://img.shields.io/badge/external%20crates-0-10b981" alt="Zero External Crates">
</p>

Pure C eBPF (`struct_ops`) + C++20 (`engine-io`) + `std`-only Rust (`faultplaned`). Designed to eliminate microVM cold-start `userfaultfd` tail-latency storms, CXL hardware lock-in, and cross-tenant deduplication leaks.

## Architecture

1. **3-Tier Sovereign Memory Hierarchy (Zero CXL Hardware Lock-in)**
   - **Tier-0 Hot-LRU DRAM**: Bounded per-host hot working set with nanosecond hits.
   - **Tier-1 L1 Compressed-RAM ZPool**: Hybrid Zero + RLE + LZ-Fast compressed RAM pool (`shared_ptr` zero-copy same-tenant dedup) delivering sub-microsecond p99 fault-ins without CXL DIMMs or 100 µs NVMe miss cliffs.
   - **Tier-2 L2 SIV-Encrypted NVMe**: Linux `io_uring` (with POSIX fallback), NIBBLX-512 2-Pass SIV AEAD with Kernel CSPRNG or 32-byte KMS key, and crash-safe `fsync()` online compaction.
2. **Cryptographic Per-Tenant Trust-Zone Dedup (`0xNB-KV`)**
   - `fp_engine_set_vm_tenant(vm_id, tenant_id)` binds both `SwissDedupTable` lookup hashes and NIBBLX-512 SIV AAD to tenant-scoped domain hashes.
   - Same-tenant VMs deduplicate with 0 extra bytes; cross-tenant VMs are cryptographically blocked from sharing pages or leaking page existence.
3. **REAP-Style Batch Working-Set Prefetch**
   - `fp_engine_prefetch_batch(vm_id, base_vaddr, count)` warms contiguous working-set pages from L1 ZPool / L2 NVMe into Tier-0 Hot-LRU in a single locked pass.
4. **Crash-Safe SIV-Authenticated Cold-Tier Manifest**
   - `fp_engine_save_manifest()` flushes ZPool to L2 NVMe, `fsync()`s backing storage, seals the index and tenant map with NIBBLX-512 SIV AEAD, and atomically renames `<backing_path>.manifest`. Restarts with `FAULTPLANE_SIV_MASTER_KEY` reload and verify all cold pages (wrong key fails closed).
5. **Active-Passive HA, Signed Heartbeats & Production Ops Pack (`deploy/`)**
   - Constant-time Bearer/MAC auth, 1024-bit Anti-Replay window (`409 Conflict`), NIBBLX BlackBox hash-chained audit log, Active-Passive HA endpoints (`/api/v1/cluster/status`, `/api/v1/cluster/promote`), and signed TCP CLI heartbeats (`faultplaned heartbeat`).
   - Ships with `deploy/install.sh`, `deploy/verify_e2e.sh`, `deploy/faultplaned.service`, `deploy/nginx-mtls.conf`, `deploy/prometheus-alerts.yml`, and `deploy/grafana-dashboard.json`.

## Verified Benchmarks (`make bench`)

| Metric | Result |
| :--- | :--- |
| **L1 ZPool Fault Latency** | `0.53 µs` p50 / `0.88 µs` p99 (**36.02x** faster than L2 SIV-NVMe-only `19.09 µs` p50 / `90.82 µs` p99) |
| **REAP Batch Prefetch (128 pages)** | `382.51 µs` (`~2.99 µs`/page) |
| **16 MiB Snapshot Drain** | `36.32 ms` (`438.81x` ratio, `2,048` zero-pages skipped, `2,431` same-tenant dedup hits, `132` cross-tenant blocks) |
| **Live QEMU Reclaim (`verify_qemu_live.sh`)** | `101.31 MiB` -> `37.44 MiB` `VmRSS` (**`63.87 MiB` reclaimed**, `0.41 ms` REAP restore, `0` corrupt bytes, QMP `RUNNING`) |
| **Daemon Footprint (`systemd`)** | `5.5 MB` RSS (`5.8 MB` peak) |

## Quickstart

### Build, Test & Benchmark
```bash
git clone https://github.com/NIBBLX/nibblx-faultplane.git
cd nibblx-faultplane
RUSTFLAGS="-D warnings" make test
make test-sanitizers
make bench
```

### Run Locally
```bash
FAULTPLANE_API_TOKEN="faultplane-dev-123" \
  ./faultplaned/target/release/faultplaned serve 127.0.0.1:9108
```

### Production Install & Live E2E Verification
```bash
sudo env "PATH=$PATH" "RUSTUP_HOME=$HOME/.rustup" "CARGO_HOME=$HOME/.cargo" ./deploy/install.sh
bash deploy/verify_e2e.sh
```

## Repository Layout

| Path | Description |
| :--- | :--- |
| `ebpf-progs/` | Linux kernel eBPF `struct_ops` programs and UAPI headers (GPL-2.0) |
| `engine-io/` | C++20 3-Tier memory engine, NIBBLX-512 SIV AEAD, 0xNB-KV SwissTable, ZPool, C FFI |
| `faultplaned/` | Zero-dependency Rust control plane daemon, HA API, BlackBox audit log, Fleet Console |
| `bench-harness/` | Head-to-head L1 ZPool vs L2 SIV-NVMe, REAP prefetch, and tenant dedup benchmark |
| `qemu-bridge/` | Zero-dependency C++20 live QEMU hypervisor QMP + shared-RAM reclaim bridge (`faultplane-qemu`) |
| `deploy/` | `install.sh`, `verify_e2e.sh`, `systemd` unit, TLS 1.3 `nginx` mTLS config, Prometheus & Grafana |
| `assets/` | Transparent Light/Dark theme README brand artwork (`CLICK · DROP · DONE`) |

## Open-Core License Boundaries

| Component | License |
| :--- | :--- |
| `ebpf-progs/` | [GPL-2.0](LICENSE-GPL-2.0) |
| `engine-io/`, `bench-harness/`, `deploy/`, core `faultplaned` | [Apache-2.0](LICENSE-APACHE-2.0) |
| Enterprise Fleet Console & multi-node control plane modules | [Commercial](LICENSE-COMMERCIAL.md) |

See [NOTICE](NOTICE) for attribution and NIBBLX trademark terms.

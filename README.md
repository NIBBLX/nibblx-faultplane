# NIBBLX FaultPlane Enterprise v4.1.0 — Sovereign Multi-Tier Memory Fabric

[[https://github.com/NIBBLX/nibblx-faultplane/actions/workflows/ci.yml/badge.svg]](https://github.com/NIBBLX/nibblx-faultplane/actions/workflows/ci.yml)


**Own Every Bit.** Zero external crate dependencies. Pure C eBPF (`struct_ops`) + C++20 (`engine-io`) + `std`-only Rust (`faultplaned`).

## v4.1.0 Architecture Highlights
1. **3-Tier Memory Hierarchy (Zero CXL Hardware Lock-in)**:
   - **Tier-0 Hot-LRU DRAM** (nanosecond hits, bounded per-host capacity)
   - **Tier-1 L1 Compressed-RAM ZPool** (Hybrid Zero+RLE+LZ-Fast in RAM, sub-5 µs fault-in without expensive CXL hardware or 100 µs NVMe miss cliffs)
   - **Tier-2 L2 SIV-Encrypted NVMe** (Linux `io_uring` + POSIX fallback, NIBBLX-512 2-Pass SIV AEAD with Kernel CSPRNG or 32-byte KMS key, crash-safe `fsync()` compaction)
2. **Cryptographic Per-Tenant Trust-Zone Dedup Isolation**:
   - `fp_engine_set_vm_tenant(vm_id, tenant_id)` binds both the 0xNB-KV SwissTable dedup key and NIBBLX-512 SIV AAD to `tenant_id`.
   - Same-tenant VMs deduplicate with 0 extra bytes; cross-tenant VMs are mathematically prevented from sharing pages or leaking page existence.
3. **REAP-Style Batch Working-Set Prefetch (`fp_engine_prefetch_batch`)**:
   - Warms contiguous working-set pages from L1 ZPool / L2 NVMe into Tier-0 Hot-LRU in a single locked pass, avoiding Firecracker `userfaultfd` per-fault round-trip storms.
4. **Crash-Safe SIV-Authenticated Cold-Tier Manifest (`fp_engine_save_manifest`)**:
   - Flushes L1 ZPool to L2 NVMe, `fsync()`s backing storage, seals the full cold-tier index + tenant map with NIBBLX-512 SIV AEAD, and atomically renames `<backing_path>.manifest`. Restarts with `FAULTPLANE_SIV_MASTER_KEY` reload and authenticate all cold pages (wrong key fails closed).
5. **Production Security & Deployment Pack (`deploy/`)**:
   - Constant-time Bearer/MAC auth, 1024-bit Anti-Replay window (`409 Conflict`), NIBBLX BlackBox hash-chained audit log, zero token leak in HTML, strict XSS/CSP/socket-timeout/64 KiB body caps.
   - Includes `deploy/faultplaned.service` (hardened systemd unit), `deploy/nginx-mtls.conf` (TLS 1.3 + mTLS reverse proxy), and `deploy/faultplane.env.example`.

## Build, Verify & Run
```bash
cd faultplane
RUSTFLAGS="-D warnings" make test
make test-sanitizers
make bench
FAULTPLANE_API_TOKEN="faultplane-dev-123" ./faultplaned/target/release/faultplaned serve 127.0.0.1:9108
```

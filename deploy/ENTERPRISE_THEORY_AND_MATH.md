# FaultPlane Enterprise v2.0.0 — Engineering Theory, Mathematical Models & Capacity Calculations

This document formalizes the systems theory, queueing math, storage write-amplification bounds, and fleet economics behind **FaultPlane Enterprise v2.0.0** (built on the ACM SOSP 2026 Best Paper *It's the Kernel's Fault! Custom Page Fault Handling With bpf_fault*, DOI `10.1145/3830418.3843896`).

---

## 1. Page Fault Latency & Amdahl's Law Speedup

In a traditional userspace `userfaultfd(2)` path, every write-protect (WP) or missing-page fault incurs:
1. Hardware trap $\to$ kernel `handle_mm_fault()`
2. Faulting thread sleep + enqueue onto `userfaultfd` wait queue
3. Context switch to userspace handler daemon + `read(uffd)` syscall
4. Userspace policy decision + `ioctl(UFFDIO_WRITEPROTECT / UFFDIO_COPY)`
5. Wakeup + context switch back to guest vCPU thread

Empirically (SOSP 2026 benchmarks on Linux v6.17):
- `userfaultfd` write-protect fault: $T_{\text{uffd}} = 10.8\,\mu\text{s}$ avg ($13.9\,\mu\text{s}$ p99)
- `bpf_fault` in-kernel `struct_ops` fault: $T_{\text{bpf}} = 1.6\,\mu\text{s}$ avg ($1.8\,\mu\text{s}$ p99)
- Single-fault speedup:
$$S_{\text{fault}} = \frac{T_{\text{uffd}}}{T_{\text{bpf}}} = \frac{10.8}{1.6} = 6.75\times$$

Under high concurrency (512 vCPU threads contending on the single `userfaultfd` file-descriptor lock), lock contention adds non-linear queueing delay:
$$S_{512\text{T}} = \frac{859\,\text{ms}}{25\,\text{ms}} = 34.36\times$$

For a workload spending fraction $f$ of its wall-clock time handling page faults during a live Firecracker microVM snapshot, Amdahl's Law predicts overall latency reduction:
$$S_{\text{overall}} = \frac{1}{(1 - f) + \frac{f}{S_{\text{fault}}}}$$
At $f = 0.80$ (write-heavy database or LLM KV-cache checkpointing), $S_{\text{overall}} = \frac{1}{0.20 + 0.80/6.75} = 3.14\times$ end-to-end throughput gain (matching the paper's measured $2\text{--}4\times$ Firecracker snapshot throughput improvement).

---

## 2. Ring-Buffer Sizing via Little's Law & Backpressure Threshold

FaultPlane decouples the in-kernel `bpf_fault` fast path from NVMe/CXL persistence using a lock-free SPSC ring buffer (`LockFreePageRing`) of capacity $C$ pages (4 KiB each).

Let:
- $\lambda$ = peak dirty-page fault arrival rate (pages/sec)
- $\mu$ = C++20 `engine-io` compression + `io_uring` NVMe drain rate (pages/sec)
- $W_{\text{burst}}$ = worst-case NVMe tail flush stall (seconds), e.g., $W_{\text{burst}} = 10\,\text{ms}$

By Little's Law, the minimum ring capacity $C_{\min}$ to absorb a burst without dropping events is:
$$C_{\min} = \lceil \lambda \cdot W_{\text{burst}} \rceil$$

Example: During a 2 GB/s burst ($\lambda = 524{,}288$ pages/sec) with $W_{\text{burst}} = 5\,\text{ms}$:
$$C_{\min} = 524{,}288 \times 0.005 \approx 2{,}622\text{ pages} \implies \text{next power of two } C = 4{,}096\text{ pages } (16\,\text{MiB})$$

FaultPlane sets the backpressure watermark at $\theta = 80\%$ ($0.80 \cdot C = 3{,}276$ pages). When occupancy $q \ge \theta C$, `fp_engine_stats_t.backpressure_active = 1` signals `faultplaned` to gracefully throttle eviction aggressiveness and engage the `userfaultfd` safe fallback so zero pages are silently lost.

---

## 3. Bounded Hot-LRU Cache & Online Log Compaction Math

`ColdTierStore` maintains:
- A bounded in-DRAM **Hot-LRU cache** of $K$ pages ($O(1)$ `std::list` + `std::unordered_map`).
- An append-only compressed cold log (`io_uring` `IORING_OP_WRITE` / `IORING_OP_READ` with automatic POSIX `pread`/`pwrite` fallback).

Let:
- $B_{\text{live}}$ = sum of compressed byte lengths of live `(vm_id, vaddr)` entries in the index
- $B_{\text{file}}$ = physical file size on NVMe

Space amplification is:
$$\text{SA} = \frac{B_{\text{file}}}{B_{\text{live}}}$$

When overwrites accumulate stale records ($\text{SA} > 1.5$), `fp_engine_compact_tier()` rewrites only live records into a compacted segment and truncates the backing file, reclaiming:
$$B_{\text{reclaimed}} = B_{\text{file}} - B_{\text{live}}$$
Because zero-filled pages are deduplicated in metadata (`FLAG_ZERO_PAGE`, 0 payload bytes written) and sparse pages are RLE-compressed, effective write amplification to NVMe is:
$$\text{WA}_{\text{eff}} = \frac{(1 - z)}{\text{CR}_{\text{non-zero}}} \cdot \text{SA}$$
where $z$ is the zero-page fraction (typically $0.35\text{--}0.55$ in Firecracker microVMs) and $\text{CR}_{\text{non-zero}}$ is the RLE compression ratio on sparse pages. For $z = 0.50$, $\text{CR}_{\text{non-zero}} = 5.0$, and $\text{SA} = 1.2$:
$$\text{WA}_{\text{eff}} = \frac{0.50}{5.0} \times 1.2 = 0.12\quad (88\%\text{ reduction in NVMe wear})$$

---

## 4. Linux cgroup v2 PSI Closed-Loop Control Law

To prevent noisy-neighbor memory starvation across multi-tenant microVMs, `faultplaned` reads `/proc/pressure/memory` (and per-tenant `<cgroup>/memory.pressure`) for the 10-second full-stall percentage $\text{PSI}_{\text{full},10}$.

The `PolicyAutopilot` state machine selects `(aggressiveness, prefetch_pages)` as:
- **Conservative** (`prefetch = 2`): if `backpressure_active == 1` OR $\text{PSI}_{\text{full},10} > 10.0\%$ OR $p_{99} > 1.5 \cdot \text{SLO}_{p99}$
- **Aggressive** (`prefetch = 8`): if $p_{99} \le \text{SLO}_{p99}$ AND no backpressure/PSI stall
- **Balanced** (`prefetch = 4`): otherwise

---

## 5. Bare-Metal Fleet Economics (100-Node & 1,000-Node ROI)

Anchored to 2026 DDR5 bare-metal economics ($500/node/month baseline, 20–30% DRAM density overcommit via cold-tier NVMe/CXL offloading):

| Fleet Size | Annual Bare-Metal Spend | Conservative Density Gain (20%) | Target Density Gain (23% / $115/node/mo) | Peak Density Gain (30%) |
| --- | --- | --- | --- | --- |
| **100 Nodes** | $600,000 / yr | $120,000 / yr (₹1.02 Cr) | $138,000 / yr (₹1.17 Cr) | $180,000 / yr (₹1.53 Cr) |
| **1,000 Nodes** | $6,000,000 / yr | $1,200,000 / yr (₹10.2 Cr) | $1,380,000 / yr (₹11.73 Cr) | $1,800,000 / yr (₹15.3 Cr) |

*FX assumption: 1 USD = 85 INR. 90-day lean bare-metal R&D testbed (Hetzner EX44/AX102-1 + OVHcloud Advance-4): $1,650–$2,400 (₹1.55–2.25 Lakh).*

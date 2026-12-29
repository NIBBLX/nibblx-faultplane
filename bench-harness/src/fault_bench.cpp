#include "faultplane_engine.h"

#include <algorithm>
#include <chrono>
#include <csignal>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <sys/mman.h>
#include <unistd.h>
#include <vector>

namespace {

constexpr size_t kPageSize = 4096;

void wp_sigsegv_handler(int /*sig*/, siginfo_t* info, void* /*ucontext*/) {
    uintptr_t addr = reinterpret_cast<uintptr_t>(info->si_addr) & ~(kPageSize - 1U);
    ::mprotect(reinterpret_cast<void*>(addr), kPageSize, PROT_READ | PROT_WRITE);
}

struct LatencyStats {
    double avg_us = 0.0;
    double p50_us = 0.0;
    double p99_us = 0.0;
    double p999_us = 0.0;
};

LatencyStats compute_stats(std::vector<double>& samples) {
    LatencyStats s{};
    if (samples.empty()) return s;
    std::sort(samples.begin(), samples.end());
    double sum = 0.0;
    for (double v : samples) sum += v;
    s.avg_us  = sum / static_cast<double>(samples.size());
    s.p50_us  = samples[samples.size() * 50 / 100];
    s.p99_us  = samples[samples.size() * 99 / 100];
    s.p999_us = samples[std::min(samples.size() - 1, samples.size() * 999 / 1000)];
    return s;
}

LatencyStats bench_kernel_demand_faults(size_t num_pages) {
    const size_t bytes = num_pages * kPageSize;
    auto* mem = static_cast<uint8_t*>(
        ::mmap(nullptr, bytes, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0));
    std::vector<double> samples;
    samples.reserve(num_pages);

    for (size_t i = 0; i < num_pages; ++i) {
        auto t0 = std::chrono::steady_clock::now();
        mem[i * kPageSize] = static_cast<uint8_t>(i & 0xFFU);
        auto t1 = std::chrono::steady_clock::now();
        samples.push_back(std::chrono::duration<double, std::micro>(t1 - t0).count());
    }
    ::munmap(mem, bytes);
    return compute_stats(samples);
}

LatencyStats bench_userspace_wp_trap(size_t num_pages) {
    const size_t bytes = num_pages * kPageSize;
    auto* mem = static_cast<uint8_t*>(
        ::mmap(nullptr, bytes, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0));
    std::memset(mem, 1, bytes);
    ::mprotect(mem, bytes, PROT_READ);

    struct sigaction sa{};
    sa.sa_sigaction = wp_sigsegv_handler;
    sa.sa_flags = SA_SIGINFO;
    sigemptyset(&sa.sa_mask);
    struct sigaction old_sa{};
    ::sigaction(SIGSEGV, &sa, &old_sa);

    std::vector<double> samples;
    samples.reserve(num_pages);
    for (size_t i = 0; i < num_pages; ++i) {
        auto t0 = std::chrono::steady_clock::now();
        mem[i * kPageSize] = static_cast<uint8_t>((i + 3U) & 0xFFU);
        auto t1 = std::chrono::steady_clock::now();
        samples.push_back(std::chrono::duration<double, std::micro>(t1 - t0).count());
    }

    ::sigaction(SIGSEGV, &old_sa, nullptr);
    ::munmap(mem, bytes);
    return compute_stats(samples);
}

LatencyStats bench_tier_fault_in(uint32_t zpool_cap, size_t num_pages, const char* path) {
    /* hot_lru_capacity = 0 forces every fault_in to hit either L1 ZPool or L2 SIV-Encrypted NVMe */
    fp_engine_config_t cfg{1024, 80, 0, zpool_cap, 1, 1, 1, 0, path, nullptr};
    fp_engine_t* eng = fp_engine_create(&cfg);
    std::vector<uint8_t> page(kPageSize, 0);
    const char* pat = "{\"service\":\"nibblx-v4\",\"tier\":\"benchmark\",\"region\":\"in-south-1\"}";
    for (size_t p = 0; p < kPageSize; p += std::strlen(pat)) {
        std::memcpy(page.data() + p, pat, std::min(std::strlen(pat), kPageSize - p));
    }
    for (size_t i = 0; i < num_pages; ++i) {
        page[0] = static_cast<uint8_t>(i & 0xFFU);
        page[1] = static_cast<uint8_t>((i >> 8) & 0xFFU);
        fp_engine_evict_cold(eng, 1, i * kPageSize, page.data());
    }

    std::vector<double> samples;
    samples.reserve(num_pages);
    uint8_t out[kPageSize]{};
    for (size_t i = 0; i < num_pages; ++i) {
        auto t0 = std::chrono::steady_clock::now();
        fp_engine_fault_in(eng, 1, i * kPageSize, out);
        auto t1 = std::chrono::steady_clock::now();
        samples.push_back(std::chrono::duration<double, std::micro>(t1 - t0).count());
    }
    fp_engine_destroy(eng);
    return compute_stats(samples);
}

} // namespace

int main() {
    constexpr size_t kFaultPages = 2048;
    constexpr size_t kSnapPages  = 4096; /* 16 MiB simulated Firecracker snapshot burst */

    auto kern = bench_kernel_demand_faults(kFaultPages);
    auto trap = bench_userspace_wp_trap(kFaultPages);

    /* Head-to-head: L2 SIV-NVMe-only vs NIBBLX v4.0.0 L1 Compressed-RAM ZPool */
    auto l2_only = bench_tier_fault_in(0, 256, "/tmp/fp_bench_v4_l2only.bin");
    auto l1_zpool = bench_tier_fault_in(512, 256, "/tmp/fp_bench_v4_zpool.bin");

    /* Full v4.0.0 Sovereign Multi-Tier Fabric: Hot-LRU (128) -> L1 ZPool (1024) -> L2 SIV-NVMe */
    fp_engine_config_t cfg{4096, 80, 128, 1024, 1, 1, 1, 0, "/tmp/fp_bench_v4_tier.bin", nullptr};
    fp_engine_t* eng = fp_engine_create(&cfg);
    if (!eng) {
        std::fprintf(stderr, "Failed to create fp_engine\n");
        return 1;
    }

    std::vector<uint8_t> json_page(kPageSize, 0);
    const char* pattern = "{\"service\":\"nibblx-vm\",\"runtime\":\"python3.12\",\"tier\":\"sovereign-v4\"}";
    const size_t pat_len = std::strlen(pattern);
    for (size_t p = 0; p < kPageSize; p += pat_len) {
        std::memcpy(json_page.data() + p, pattern, std::min(pat_len, kPageSize - p));
    }
    std::vector<uint8_t> zero_page(kPageSize, 0);

    auto t0 = std::chrono::steady_clock::now();
    for (size_t i = 0; i < kSnapPages; ++i) {
        const uint8_t* src = (i % 2 == 0) ? zero_page.data() : json_page.data();
        fp_engine_ingest_page(eng, 1, i * kPageSize, 3, src);
    }
    uint32_t drained = fp_engine_drain_batch(eng, static_cast<uint32_t>(kSnapPages));
    auto t1 = std::chrono::steady_clock::now();

    /* Tenant-Isolated Cross-VM Dedup + NIBBLX-512 SIV Burst:
     * Tenant 100 (VMs 10..13) share 128 runtime pages -> dedup hits
     * Tenant 200 (VM 20) evicts identical 128 pages -> cryptographically isolated! */
    for (uint32_t vm = 10; vm < 14; ++vm) fp_engine_set_vm_tenant(eng, vm, 100);
    fp_engine_set_vm_tenant(eng, 20, 200);

    auto td0 = std::chrono::steady_clock::now();
    for (uint32_t vm : {10U, 11U, 12U, 13U, 20U}) {
        for (size_t p = 0; p < 128; ++p) {
            json_page[0] = static_cast<uint8_t>(p & 0xFFU);
            fp_engine_evict_cold(eng, vm, p * kPageSize, json_page.data());
        }
    }
    /* REAP-style Batch Working-Set Prefetch: warm 128 pages for VM 10 in one call */
    auto tr0 = std::chrono::steady_clock::now();
    uint32_t reap_warmed = fp_engine_prefetch_batch(eng, 10, 0, 128);
    auto tr1 = std::chrono::steady_clock::now();
    double reap_128p_us = std::chrono::duration<double, std::micro>(tr1 - tr0).count();

    uint8_t verify_buf[kPageSize]{};
    for (size_t p = 0; p < 64; ++p) {
        fp_engine_fault_in(eng, 10, p * kPageSize, verify_buf);
    }
    auto td1 = std::chrono::steady_clock::now();
    double dedup_siv_ms = std::chrono::duration<double, std::milli>(td1 - td0).count();

    fp_engine_flush_zpool(eng);
    uint64_t reclaimed = fp_engine_compact_tier(eng);

    double elapsed_ms = std::chrono::duration<double, std::milli>(t1 - t0).count();
    double raw_mb = (static_cast<double>(drained) * kPageSize) / (1024.0 * 1024.0);
    double gb_s = (raw_mb / 1024.0) / (elapsed_ms / 1000.0);

    fp_engine_stats_t st{};
    fp_engine_get_stats(eng, &st);
    double ratio = st.compressed_bytes_out > 0
        ? static_cast<double>(st.raw_bytes_in) / static_cast<double>(st.compressed_bytes_out)
        : 0.0;
    double zpool_speedup = (l1_zpool.p50_us > 0.0) ? (l2_only.p50_us / l1_zpool.p50_us) : 0.0;

    std::printf("{\n");
    std::printf("  \"host_kernel_demand_fault_us\": {\"avg\": %.2f, \"p50\": %.2f, \"p99\": %.2f, \"p999\": %.2f},\n",
                kern.avg_us, kern.p50_us, kern.p99_us, kern.p999_us);
    std::printf("  \"userspace_wp_trap_us\": {\"avg\": %.2f, \"p50\": %.2f, \"p99\": %.2f, \"p999\": %.2f},\n",
                trap.avg_us, trap.p50_us, trap.p99_us, trap.p999_us);
    std::printf("  \"head_to_head_tier_fault_us\": {\n");
    std::printf("    \"l2_siv_nvme_only\": {\"avg\": %.2f, \"p50\": %.2f, \"p99\": %.2f},\n",
                l2_only.avg_us, l2_only.p50_us, l2_only.p99_us);
    std::printf("    \"v4_l1_compressed_zpool\": {\"avg\": %.2f, \"p50\": %.2f, \"p99\": %.2f},\n",
                l1_zpool.avg_us, l1_zpool.p50_us, l1_zpool.p99_us);
    std::printf("    \"zpool_p50_speedup_x\": %.2f,\n", zpool_speedup);
    std::printf("    \"reap_batch_prefetch_128p_us\": %.2f,\n", reap_128p_us);
    std::printf("    \"reap_warmed_pages\": %u\n", reap_warmed);
    std::printf("  },\n");
    std::printf("  \"engine_io_snapshot_drain\": {\"pages\": %u, \"raw_mb\": %.2f, \"elapsed_ms\": %.2f, \"throughput_gb_s\": %.3f, \"compression_ratio\": %.2f, \"zero_pages_skipped\": %llu},\n",
                drained, raw_mb, elapsed_ms, gb_s, ratio,
                static_cast<unsigned long long>(st.pages_zero_skipped));
    std::printf("  \"nibblx_v4_sovereign_fabric\": {\"io_uring_active\": %u, \"uffd_syscall_available\": %u, \"encryption_active\": %u, \"dedup_active\": %u, \"dedup_hits\": %llu, \"dedup_bytes_saved\": %llu, \"tenant_isolation_blocks\": %llu, \"zpool_hits\": %llu, \"l2_nvme_spills\": %llu, \"reap_prefetched_pages\": %llu, \"encrypted_pages_written\": %llu, \"crypto_auth_verified\": %llu, \"crypto_auth_failures\": %llu, \"compaction_bytes_reclaimed\": %llu, \"dedup_siv_burst_ms\": %.2f}\n",
                st.io_uring_active,
                st.uffd_syscall_available,
                st.encryption_active,
                st.dedup_active,
                static_cast<unsigned long long>(st.dedup_hits),
                static_cast<unsigned long long>(st.dedup_bytes_saved),
                static_cast<unsigned long long>(st.tenant_isolation_blocks),
                static_cast<unsigned long long>(st.zpool_hits),
                static_cast<unsigned long long>(st.l2_nvme_spills),
                static_cast<unsigned long long>(st.reap_prefetched_pages),
                static_cast<unsigned long long>(st.encrypted_pages_written),
                static_cast<unsigned long long>(st.crypto_auth_verified),
                static_cast<unsigned long long>(st.crypto_auth_failures),
                static_cast<unsigned long long>(reclaimed),
                dedup_siv_ms);
    std::printf("}\n");

    fp_engine_destroy(eng);
    return 0;
}

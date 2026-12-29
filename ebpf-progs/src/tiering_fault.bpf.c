/* SPDX-License-Identifier: GPL-2.0 */
/*
 * FaultPlane NVMe / CXL Memory-Tiering eBPF struct_ops Handler
 *
 * Tracks page-fault heat and signals cold-page fault-ins to the C++20
 * storage engine without requiring userspace handler context switches
 * on hot-page accesses.
 */

#ifdef __BPF__
#include "vmlinux.h"
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>
#else
#include <stdint.h>
#include <stddef.h>
#define SEC(name) __attribute__((section(name), used))
#define BPF_MAP_TYPE_HASH 1
#define BPF_MAP_TYPE_PERCPU_ARRAY 6
#define BPF_ANY 0
#define __uint(name, val) int (*name)[val]
#define __type(name, val) typeof(val) *name
static inline void *bpf_map_lookup_elem(void *map, const void *key) {
    (void)map; (void)key; return NULL;
}
static inline long bpf_map_update_elem(void *map, const void *key, const void *val, uint64_t flags) {
    (void)map; (void)key; (void)val; (void)flags; return 0;
}
static inline uint64_t bpf_ktime_get_ns(void) { return 0; }
#endif

#include "../include/bpf_fault_uapi.h"

char LICENSE[] SEC("license") = "GPL";

struct fp_page_heat {
    uint64_t last_access_ns;
    uint32_t access_count;
    uint32_t tier; /* 0 = DRAM, 1 = CXL, 2 = NVMe */
};

struct {
    __uint(type, BPF_MAP_TYPE_HASH);
    __uint(max_entries, 262144); /* Track up to 1 GiB of 4 KiB pages per region */
    __type(key, uint64_t);       /* Page-aligned virtual address */
    __type(value, struct fp_page_heat);
} fp_page_heat_map SEC(".maps");

struct {
    __uint(type, BPF_MAP_TYPE_PERCPU_ARRAY);
    __uint(max_entries, 1);
    __type(key, uint32_t);
    __type(value, struct fp_bpf_stats);
} fp_tier_stats SEC(".maps");

SEC("struct_ops/handle_minor_fault")
int fp_tier_handle_minor(struct bpf_fault_ops_ctx *ctx, unsigned char *page) {
    (void)page;
    uint64_t page_addr = (uint64_t)ctx->address & ~((uint64_t)FP_PAGE_SIZE - 1ULL);
    uint64_t now = bpf_ktime_get_ns();

    struct fp_page_heat *h =
        (struct fp_page_heat *)bpf_map_lookup_elem(&fp_page_heat_map, &page_addr);
    if (h) {
        h->last_access_ns = now;
        h->access_count += 1;
        h->tier = 0; /* Promoted to DRAM */
    } else {
        struct fp_page_heat init = {
            .last_access_ns = now,
            .access_count   = 1,
            .tier           = 0,
        };
        bpf_map_update_elem(&fp_page_heat_map, &page_addr, &init, BPF_ANY);
    }

    uint32_t z = 0;
    struct fp_bpf_stats *st = (struct fp_bpf_stats *)bpf_map_lookup_elem(&fp_tier_stats, &z);
    if (st) {
        st->minor_faults += 1;
    }
    return BPF_FAULT_OK;
}

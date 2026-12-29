/* SPDX-License-Identifier: GPL-2.0 */
/*
 * FaultPlane Enterprise v2.0.0 — Zero-Spike Live Snapshot eBPF struct_ops Handler
 * Captures pre-image of write-protected guest RAM pages in faulting vCPU context,
 * tagging cgroup v2 tenant ID and 2 MiB THP alignment hints.
 */

#ifdef __BPF__
#include "vmlinux.h"
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_tracing.h>
#else
#include <stdint.h>
#include <stddef.h>
#define SEC(name) __attribute__((section(name), used))
#define BPF_MAP_TYPE_RINGBUF 27
#define BPF_MAP_TYPE_PERCPU_ARRAY 6
#define __uint(name, val) int (*name)[val]
#define __type(name, val) typeof(val) *name
static inline void *bpf_ringbuf_reserve(void *ringbuf, uint64_t size, uint64_t flags) {
    (void)ringbuf; (void)size; (void)flags; return NULL;
}
static inline void bpf_ringbuf_submit(void *data, uint64_t flags) {
    (void)data; (void)flags;
}
static inline void *bpf_map_lookup_elem(void *map, const void *key) {
    (void)map; (void)key; return NULL;
}
static inline uint64_t bpf_ktime_get_ns(void) { return 0; }
static inline uint64_t bpf_get_current_pid_tgid(void) { return 0; }
static inline uint64_t bpf_get_current_cgroup_id(void) { return 1; }
#endif

#include "../include/bpf_fault_uapi.h"

char LICENSE[] SEC("license") = "GPL";

struct {
    __uint(type, BPF_MAP_TYPE_RINGBUF);
    __uint(max_entries, 64 * 1024 * 1024);
} fp_snapshot_rb SEC(".maps");

struct {
    __uint(type, BPF_MAP_TYPE_PERCPU_ARRAY);
    __uint(max_entries, 1);
    __type(key, uint32_t);
    __type(value, struct fp_bpf_stats);
} fp_stats_map SEC(".maps");

static __always_inline struct fp_bpf_stats *get_stats(void) {
    uint32_t key = 0;
    return (struct fp_bpf_stats *)bpf_map_lookup_elem(&fp_stats_map, &key);
}

SEC("struct_ops/handle_wp_fault")
int fp_handle_wp_fault(struct bpf_fault_ops_ctx *ctx, unsigned char *page) {
    struct fp_bpf_stats *st = get_stats();
    uint32_t flags = 0;
    if (((uint64_t)ctx->address & ((uint64_t)FP_HUGEPAGE_SIZE - 1ULL)) == 0ULL) {
        flags |= FP_FLAG_HUGEPAGE;
        if (st) st->hugepage_faults += 1;
    }
    if (st) st->wp_faults += 1;

    struct fp_page_event *ev =
        (struct fp_page_event *)bpf_ringbuf_reserve(&fp_snapshot_rb, sizeof(*ev), 0);
    if (!ev) {
        if (st) st->ringbuf_drops += 1;
        return BPF_FAULT_OK;
    }

    ev->timestamp_ns = bpf_ktime_get_ns();
    ev->vaddr        = (uint64_t)ctx->address;
    ev->cgroup_id    = bpf_get_current_cgroup_id();
    ev->vm_id        = (uint32_t)(bpf_get_current_pid_tgid() >> 32);
    ev->fault_type   = BPF_FAULT_TYPE_WP;
    ev->payload_len  = FP_PAGE_SIZE;
    ev->flags        = flags;

    __builtin_memcpy(ev->page_data, page, FP_PAGE_SIZE);
    bpf_ringbuf_submit(ev, 0);

    if (st) st->bytes_captured += FP_PAGE_SIZE;
    return BPF_FAULT_OK;
}

SEC("struct_ops/handle_missing_fault")
int fp_handle_missing_fault(struct bpf_fault_ops_ctx *ctx, unsigned char *page) {
    (void)ctx;
    struct fp_bpf_stats *st = get_stats();
    if (st) st->missing_faults += 1;
    __builtin_memset(page, 0, FP_PAGE_SIZE);
    return BPF_FAULT_OK;
}

SEC("struct_ops/handle_fork")
int fp_handle_fork(struct bpf_fault_fork_ctx *ctx) {
    (void)ctx;
    struct fp_bpf_stats *st = get_stats();
    if (st) st->fork_events += 1;
    return BPF_FAULT_OK;
}

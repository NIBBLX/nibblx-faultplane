/* SPDX-License-Identifier: GPL-2.0 */
/*
 * FaultPlane Enterprise v2.0.0 — bpf_fault UAPI & Ring-Buffer Contract
 * Grounded in SOSP 2026 "It's the Kernel's Fault! Custom Page Fault Handling With bpf_fault"
 * Supports 4 KiB base pages, 2 MiB THP/Hugepage flags, and cgroup v2 multi-tenant isolation.
 */
#ifndef FAULTPLANE_BPF_FAULT_UAPI_H
#define FAULTPLANE_BPF_FAULT_UAPI_H

#include <stdint.h>

#define FP_PAGE_SIZE      4096U
#define FP_HUGEPAGE_SIZE  2097152U /* 2 MiB x86_64 THP / Hugepage */

/* Fault types exposed by bpf_fault struct_ops */
#define BPF_FAULT_TYPE_MISSING 1U
#define BPF_FAULT_TYPE_MINOR   2U
#define BPF_FAULT_TYPE_WP      3U

/* Event flags */
#define FP_FLAG_HUGEPAGE       (1U << 0)
#define FP_FLAG_ZERO_HINT      (1U << 1)
#define FP_FLAG_CGROUP_THROTTLED (1U << 2)

/* Return codes for struct fault_ops callbacks */
#define BPF_FAULT_OK           0
#define BPF_FAULT_SIGBUS      -1

struct bpf_fault_ops_ctx {
    unsigned long address;
    unsigned long real_address;
    uint8_t fault_type;
    uint8_t _pad[7];
};

struct bpf_fault_fork_ctx {
    uint32_t parent_pid;
    uint32_t child_pid;
    unsigned long vma_start;
    unsigned long vma_end;
};

struct fp_page_event {
    uint64_t timestamp_ns;
    uint64_t vaddr;
    uint64_t cgroup_id;
    uint32_t vm_id;
    uint32_t fault_type;
    uint32_t payload_len;
    uint32_t flags;
    uint8_t  page_data[FP_PAGE_SIZE];
};

struct fp_bpf_stats {
    uint64_t missing_faults;
    uint64_t minor_faults;
    uint64_t wp_faults;
    uint64_t hugepage_faults;
    uint64_t fork_events;
    uint64_t ringbuf_drops;
    uint64_t bytes_captured;
};

#endif /* FAULTPLANE_BPF_FAULT_UAPI_H */

# FaultPlane Commercial & Open-Core License Boundary

- **GPL-2.0 Components (`ebpf-progs/` & Linux kernel patches):**
  Licensed under GNU GPL v2.0 (`LICENSE-GPL-2.0`). All eBPF `struct_ops` programs declare `SEC("license") = "GPL"`.

- **Proprietary / Commercial Userspace Components (`engine-io/`, `faultplaned/`):**
  Separate userspace processes communicating with the kernel exclusively over standard Linux syscalls (`bpf()`, `pread`/`pwrite`, `mmap`) and BPF maps/ring buffers. Copyright (c) 2026 FaultPlane. All rights reserved.

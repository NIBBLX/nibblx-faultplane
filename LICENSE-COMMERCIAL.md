# NIBBLX FaultPlane Enterprise — Commercial & Open-Core License Boundary

Copyright (c) 2026 NIBBLX. OWN EVERY BIT. All rights reserved.

- **GPL-2.0 Kernel Components (`ebpf-progs/`):**
  Licensed strictly under GNU GPL v2.0 (`LICENSE-GPL-2.0`). All eBPF `struct_ops` programs declare `SEC("license") = "GPL"`.

- **Apache-2.0 Open-Core Userspace (`engine-io/`, `bench-harness/`, `deploy/`, core `faultplaned` CLI/FFI runtime):**
  Licensed under the Apache License, Version 2.0 (`LICENSE-APACHE-2.0`).

- **Commercial Enterprise Modules (`faultplaned/src/dashboard.rs`, `faultplaned/src/fleet.rs`, `faultplaned/assets/*`, multi-node REST control plane, NDJSON audit exports, and managed SLA support):**
  Separate userspace modules communicating with the kernel exclusively over standard Linux syscalls and BPF maps/ring buffers. Commercial production redistribution or white-label resale requires a commercial license from NIBBLX. See `NOTICE` for trademark boundaries.

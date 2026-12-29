use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeMode {
    /// Native Linux v6.17+ bpf_fault struct_ops active in kernel.
    BpfFaultNative,
    /// Graceful zero-downtime fallback to userspace userfaultfd / simulator mode.
    UserfaultfdFallback,
}

#[derive(Debug, Clone)]
pub struct KernelProbeReport {
    pub kernel_release: String,
    pub has_btf_vmlinux: bool,
    pub has_bpf_fault_ops: bool,
    pub unprivileged_uffd_enabled: bool,
    pub selected_mode: RuntimeMode,
}

pub fn probe_kernel() -> KernelProbeReport {
    let kernel_release = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());

    let has_btf_vmlinux = Path::new("/sys/kernel/btf/vmlinux").exists();

    // Check kallsyms/kernel release for bpf_fault struct_ops symbols on patched Linux v6.17+ hosts
    let has_bpf_fault_ops = fs::read_to_string("/proc/kallsyms")
        .map(|s| s.contains("bpf_fault_ops") || s.contains("handle_wp_fault"))
        .unwrap_or(false)
        || kernel_release.contains("bpf-fault");

    let unprivileged_uffd_enabled = fs::read_to_string("/proc/sys/vm/unprivileged_userfaultfd")
        .map(|s| s.trim() == "1")
        .unwrap_or(false);

    let selected_mode = if has_bpf_fault_ops && has_btf_vmlinux {
        RuntimeMode::BpfFaultNative
    } else {
        RuntimeMode::UserfaultfdFallback
    };

    KernelProbeReport {
        kernel_release,
        has_btf_vmlinux,
        has_bpf_fault_ops,
        unprivileged_uffd_enabled,
        selected_mode,
    }
}

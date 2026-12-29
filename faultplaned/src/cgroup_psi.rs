use std::fs;
use std::path::Path;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct PsiMetrics {
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub some_avg300: f64,
    pub some_total_us: u64,
    pub full_avg10: f64,
    pub full_avg60: f64,
    pub full_avg300: f64,
    pub full_total_us: u64,
    pub available: bool,
}

#[derive(Debug, Clone)]
pub struct TenantQuotaStatus {
    pub cgroup_name: String,
    pub memory_current_bytes: u64,
    pub memory_high_bytes: u64,
    pub psi: PsiMetrics,
    pub over_quota: bool,
}

/// Parses Linux PSI text format from `/proc/pressure/memory` or `<cgroup>/memory.pressure`:
/// `some avg10=0.00 avg60=0.00 avg300=0.00 total=12345`
/// `full avg10=0.00 avg60=0.00 avg300=0.00 total=6789`
pub fn parse_psi_text(content: &str) -> PsiMetrics {
    let mut m = PsiMetrics::default();
    let mut parsed_any = false;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let kind = match parts.next() {
            Some(k) => k,
            None => continue,
        };
        if kind != "some" && kind != "full" {
            continue;
        }
        parsed_any = true;
        for kv in parts {
            let mut split = kv.splitn(2, '=');
            let k = split.next().unwrap_or("");
            let v = split.next().unwrap_or("");
            match (kind, k) {
                ("some", "avg10") => m.some_avg10 = v.parse().unwrap_or(0.0),
                ("some", "avg60") => m.some_avg60 = v.parse().unwrap_or(0.0),
                ("some", "avg300") => m.some_avg300 = v.parse().unwrap_or(0.0),
                ("some", "total") => m.some_total_us = v.parse().unwrap_or(0),
                ("full", "avg10") => m.full_avg10 = v.parse().unwrap_or(0.0),
                ("full", "avg60") => m.full_avg60 = v.parse().unwrap_or(0.0),
                ("full", "avg300") => m.full_avg300 = v.parse().unwrap_or(0.0),
                ("full", "total") => m.full_total_us = v.parse().unwrap_or(0),
                _ => {}
            }
        }
    }

    m.available = parsed_any;
    m
}

pub fn read_host_memory_psi() -> PsiMetrics {
    match fs::read_to_string("/proc/pressure/memory") {
        Ok(text) => parse_psi_text(&text),
        Err(_) => PsiMetrics::default(),
    }
}

pub fn inspect_cgroup_tenant(cgroup_dir: &str, name: &str) -> TenantQuotaStatus {
    let base = Path::new(cgroup_dir);
    let psi = fs::read_to_string(base.join("memory.pressure"))
        .map(|s| parse_psi_text(&s))
        .unwrap_or_else(|_| read_host_memory_psi());

    let memory_current_bytes = fs::read_to_string(base.join("memory.current"))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);

    let memory_high_bytes = fs::read_to_string(base.join("memory.high"))
        .ok()
        .and_then(|s| {
            let trimmed = s.trim();
            if trimmed == "max" {
                Some(u64::MAX)
            } else {
                trimmed.parse::<u64>().ok()
            }
        })
        .unwrap_or(u64::MAX);

    let over_quota = memory_high_bytes != u64::MAX && memory_current_bytes > memory_high_bytes;

    TenantQuotaStatus {
        cgroup_name: name.to_string(),
        memory_current_bytes,
        memory_high_bytes,
        psi,
        over_quota,
    }
}

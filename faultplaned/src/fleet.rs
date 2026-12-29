use std::collections::BTreeMap;

use crate::kernel_probe::RuntimeMode;

#[derive(Debug, Clone)]
pub struct FleetNodeReport {
    pub node_id: String,
    pub mode: RuntimeMode,
    pub io_uring_active: bool,
    pub dram_saved_mb: f64,
    pub psi_full_avg10: f64,
    pub p99_fault_us: f64,
    pub healthy: bool,
}

#[derive(Debug, Clone)]
pub struct FleetSummary {
    pub total_nodes: usize,
    pub healthy_nodes: usize,
    pub bpf_fault_nodes: usize,
    pub total_dram_saved_gb: f64,
    pub est_monthly_savings_usd: f64,
    pub est_monthly_savings_inr: f64,
}

pub struct FleetRegistry {
    nodes: BTreeMap<String, FleetNodeReport>,
    pub inr_per_usd: f64,
}

impl FleetRegistry {
    pub fn new(inr_per_usd: f64) -> Self {
        Self {
            nodes: BTreeMap::new(),
            inr_per_usd,
        }
    }

    pub fn upsert_node(&mut self, report: FleetNodeReport) {
        self.nodes.insert(report.node_id.clone(), report);
    }

    pub fn remove_node(&mut self, node_id: &str) -> bool {
        self.nodes.remove(node_id).is_some()
    }

    pub fn summary(&self) -> FleetSummary {
        let total_nodes = self.nodes.len();
        let healthy_nodes = self.nodes.values().filter(|n| n.healthy).count();
        let bpf_fault_nodes = self
            .nodes
            .values()
            .filter(|n| n.mode == RuntimeMode::BpfFaultNative)
            .count();
        let total_dram_saved_gb: f64 = self
            .nodes
            .values()
            .map(|n| n.dram_saved_mb / 1024.0)
            .sum();

        // Conservative enterprise model: $115/node/mo average bare-metal DRAM density savings
        let est_monthly_savings_usd = (healthy_nodes as f64) * 115.0;
        let est_monthly_savings_inr = est_monthly_savings_usd * self.inr_per_usd;

        FleetSummary {
            total_nodes,
            healthy_nodes,
            bpf_fault_nodes,
            total_dram_saved_gb,
            est_monthly_savings_usd,
            est_monthly_savings_inr,
        }
    }

    pub fn to_json(&self) -> String {
        let s = self.summary();
        let mut out = format!(
            "{{\"summary\":{{\"total_nodes\":{},\"healthy_nodes\":{},\"bpf_fault_nodes\":{},\"total_dram_saved_gb\":{:.3},\"est_monthly_savings_usd\":{:.2},\"est_monthly_savings_inr\":{:.2},\"inr_per_usd\":{:.2}}},\"nodes\":[",
            s.total_nodes,
            s.healthy_nodes,
            s.bpf_fault_nodes,
            s.total_dram_saved_gb,
            s.est_monthly_savings_usd,
            s.est_monthly_savings_inr,
            self.inr_per_usd
        );

        for (idx, n) in self.nodes.values().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let mode_str = match n.mode {
                RuntimeMode::BpfFaultNative => "BpfFaultNative",
                RuntimeMode::UserfaultfdFallback => "UserfaultfdFallback",
            };
            out.push_str(&format!(
                "{{\"node_id\":\"{}\",\"mode\":\"{}\",\"io_uring_active\":{},\"dram_saved_mb\":{:.2},\"psi_full_avg10\":{:.2},\"p99_fault_us\":{:.2},\"healthy\":{}}}",
                escape_json(&n.node_id),
                mode_str,
                n.io_uring_active,
                n.dram_saved_mb,
                n.psi_full_avg10,
                n.p99_fault_us,
                n.healthy
            ));
        }

        out.push_str("]}\n");
        out
    }
}

pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

/// Parses minimal heartbeat JSON payload:
/// `{"node_id":"node-02","dram_saved_mb":512.0,"psi_full_avg10":1.2,"p99_fault_us":1.9,"bpf_fault":true}`
pub fn parse_heartbeat_json(body: &str) -> Option<FleetNodeReport> {
    let node_id = extract_json_str(body, "node_id")?;
    if node_id.trim().is_empty() {
        return None;
    }
    let dram_saved_mb = extract_json_f64(body, "dram_saved_mb").unwrap_or(0.0);
    let psi_full_avg10 = extract_json_f64(body, "psi_full_avg10").unwrap_or(0.0);
    let p99_fault_us = extract_json_f64(body, "p99_fault_us").unwrap_or(2.0);
    let bpf_fault = extract_json_bool(body, "bpf_fault").unwrap_or(false);
    let io_uring_active = extract_json_bool(body, "io_uring_active").unwrap_or(false);

    Some(FleetNodeReport {
        node_id,
        mode: if bpf_fault {
            RuntimeMode::BpfFaultNative
        } else {
            RuntimeMode::UserfaultfdFallback
        },
        io_uring_active,
        dram_saved_mb,
        psi_full_avg10,
        p99_fault_us,
        healthy: psi_full_avg10 < 50.0,
    })
}

pub fn extract_json_str(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let pos = body.find(&needle)?;
    let rest = &body[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let val_start = &after_colon[1..];
    let end = val_start.find('"')?;
    Some(val_start[..end].to_string())
}

pub fn extract_json_f64(body: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{}\"", key);
    let pos = body.find(&needle)?;
    let rest = &body[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    let end = after_colon
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(after_colon.len());
    after_colon[..end].parse::<f64>().ok()
}

pub fn extract_json_u32(body: &str, key: &str) -> Option<u32> {
    extract_json_f64(body, key).and_then(|v| {
        if v >= 0.0 && v <= (u32::MAX as f64) {
            Some(v as u32)
        } else {
            None
        }
    })
}

pub fn extract_json_bool(body: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{}\"", key);
    let pos = body.find(&needle)?;
    let rest = &body[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if after_colon.starts_with("true") {
        Some(true)
    } else if after_colon.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

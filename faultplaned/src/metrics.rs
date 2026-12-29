use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::autopilot::{AutopilotDecision, PolicyAutopilot, PolicyOverride};
use crate::cgroup_psi::{read_host_memory_psi, PsiMetrics};
use crate::dashboard::{dashboard_html, NIBBLX_ICON_PNG, NIBBLX_LOGO_PNG};
use crate::ffi::{EngineHandle, EngineStats, FP_PAGE_SIZE};
use crate::firecracker::FirecrackerCoordinator;
use crate::fleet::{
    escape_json, extract_json_f64, extract_json_str, extract_json_u32, parse_heartbeat_json,
    FleetNodeReport, FleetRegistry,
};
use crate::kernel_probe::RuntimeMode;
use crate::pq_audit::{
    ct_eq, is_valid_node_id, BlackBoxAuditLog, FleetAuthError, FleetAuthGuard,
    ANTI_REPLAY_WINDOW_BITS,
};

const MAX_HISTORY_POINTS: usize = 60;
const MAX_HTTP_REQ_BYTES: usize = 65_536;
const SOCKET_IO_TIMEOUT: Duration = Duration::from_secs(5);

pub struct HttpResponse {
    pub status: &'static str,
    pub content_type: &'static str,
    pub cache_control: &'static str,
    pub body: Vec<u8>,
}

impl HttpResponse {
    fn text(status: &'static str, content_type: &'static str, body: String) -> Self {
        Self {
            status,
            content_type,
            cache_control: "no-store",
            body: body.into_bytes(),
        }
    }

    fn asset(content_type: &'static str, bytes: &[u8]) -> Self {
        Self {
            status: "200 OK",
            content_type,
            cache_control: "public, max-age=86400",
            body: bytes.to_vec(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TelemetryPoint {
    pub ts_sec: u64,
    pub p50_us: f64,
    pub p99_us: f64,
    pub psi_some_avg10: f64,
    pub psi_full_avg10: f64,
    pub ring_occupancy_pct: u32,
    pub dram_saved_mb: f64,
}

pub struct ServerState {
    pub started_at: Instant,
    pub kernel_release: String,
    pub has_btf: bool,
    pub mode: RuntimeMode,
    pub engine: EngineHandle,
    pub autopilot: PolicyAutopilot,
    pub stats: EngineStats,
    pub decision: AutopilotDecision,
    pub psi: PsiMetrics,
    pub fleet: FleetRegistry,
    pub history: VecDeque<TelemetryPoint>,
    pub blackbox: BlackBoxAuditLog,
    pub fleet_auth: FleetAuthGuard,
    pub api_token: String,
    pub observed_p50_us: f64,
    pub observed_p99_us: f64,
    pub evict_counter: u64,
    pub cluster_role: String,
    pub peer_addr: Option<String>,
}

impl ServerState {
    pub fn uptime_sec(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn push_audit(&mut self, severity: &str, message: String) {
        let ts = self.uptime_sec();
        self.blackbox.append(ts, severity, message);
    }

    pub fn refresh_telemetry(&mut self) {
        self.psi = read_host_memory_psi();
        self.stats = self.engine.stats();

        if self.stats.pages_drained > 0 && self.stats.drain_time_ns_total > 0 {
            let avg_us = (self.stats.drain_time_ns_total as f64)
                / (self.stats.pages_drained as f64)
                / 1000.0;
            let clamped_p50 = avg_us.clamp(0.40, 25.0);
            let psi_bump = self.psi.full_avg10 * 0.15;
            self.observed_p50_us = clamped_p50;
            self.observed_p99_us = (clamped_p50 * 1.45 + psi_bump).clamp(0.80, 60.0);
        }

        self.decision = self
            .autopilot
            .evaluate(&self.stats, self.observed_p99_us, &self.psi);

        let total_saved_bytes = self
            .decision
            .dram_bytes_saved
            .saturating_add(self.stats.dedup_bytes_saved);
        let dram_saved_mb = (total_saved_bytes as f64) / (1024.0 * 1024.0);
        self.fleet.upsert_node(FleetNodeReport {
            node_id: "node-local-01".to_string(),
            mode: self.mode,
            io_uring_active: self.stats.io_uring_active == 1,
            dram_saved_mb,
            psi_full_avg10: self.psi.full_avg10,
            p99_fault_us: self.observed_p99_us,
            healthy: !self.decision.psi_throttled
                && self.stats.backpressure_active == 0
                && self.stats.crypto_auth_failures == 0
                && self.blackbox.verify_chain(),
        });

        let pt = TelemetryPoint {
            ts_sec: self.uptime_sec(),
            p50_us: self.observed_p50_us,
            p99_us: self.observed_p99_us,
            psi_some_avg10: self.psi.some_avg10,
            psi_full_avg10: self.psi.full_avg10,
            ring_occupancy_pct: self.stats.ring_occupancy_pct,
            dram_saved_mb,
        };
        if self.history.len() >= MAX_HISTORY_POINTS {
            self.history.pop_front();
        }
        self.history.push_back(pt);
    }

    pub fn active_alerts_json(&self) -> String {
        let mut alerts = Vec::new();
        if self.stats.crypto_auth_failures > 0 {
            alerts.push(format!(
                "{{\"severity\":\"CRITICAL\",\"message\":\"NIBBLX-512 SIV detected {} cold-tier page authentication failure(s)\",\"remediation\":\"Quarantine cold NVMe block and inspect tamper event\"}}",
                self.stats.crypto_auth_failures
            ));
        }
        if !self.blackbox.verify_chain() {
            alerts.push(
                "{\"severity\":\"CRITICAL\",\"message\":\"NIBBLX BlackBox audit chain integrity check FAILED\",\"remediation\":\"Rotate control-plane keys and export forensic log\"}".to_string(),
            );
        }
        if self.fleet_auth.replays_blocked > 0 {
            alerts.push(format!(
                "{{\"severity\":\"WARNING\",\"message\":\"Anti-replay window blocked {} replayed fleet heartbeat(s)\",\"remediation\":\"Inspect source node clock/sequence state\"}}",
                self.fleet_auth.replays_blocked
            ));
        }
        if self.decision.psi_throttled {
            alerts.push(format!(
                "{{\"severity\":\"CRITICAL\",\"message\":\"PSI memory full avg10 ({:.2}%) exceeded limit ({:.1}%)\",\"remediation\":\"Autopilot throttled to Conservative\"}}",
                self.psi.full_avg10, self.autopilot.max_psi_full_avg10
            ));
        }
        if self.stats.backpressure_active != 0 {
            alerts.push(
                "{\"severity\":\"WARNING\",\"message\":\"Ring buffer backpressure watermark (>=80%) active\",\"remediation\":\"Engaging userfaultfd safe fallback\"}".to_string(),
            );
        }
        if self.observed_p99_us > self.autopilot.target_p99_us {
            alerts.push(format!(
                "{{\"severity\":\"WARNING\",\"message\":\"Observed p99 fault latency ({:.2} us) exceeds SLO ({:.1} us)\",\"remediation\":\"Reduce prefetch or inspect cold NVMe queue\"}}",
                self.observed_p99_us, self.autopilot.target_p99_us
            ));
        }
        format!("[{}]", alerts.join(","))
    }

    pub fn active_alert_count(&self) -> usize {
        let mut n = 0;
        if self.stats.crypto_auth_failures > 0 {
            n += 1;
        }
        if !self.blackbox.verify_chain() {
            n += 1;
        }
        if self.fleet_auth.replays_blocked > 0 {
            n += 1;
        }
        if self.decision.psi_throttled {
            n += 1;
        }
        if self.stats.backpressure_active != 0 {
            n += 1;
        }
        if self.observed_p99_us > self.autopilot.target_p99_us {
            n += 1;
        }
        n
    }

    pub fn render_state_json(&self) -> String {
        let ratio = if self.stats.compressed_bytes_out > 0 {
            (self.stats.raw_bytes_in as f64) / (self.stats.compressed_bytes_out as f64)
        } else {
            0.0
        };
        let mode_str = match self.mode {
            RuntimeMode::BpfFaultNative => "BpfFaultNative",
            RuntimeMode::UserfaultfdFallback => "UserfaultfdFallback",
        };

        let mut hist_json = String::from("[");
        for (i, p) in self.history.iter().enumerate() {
            if i > 0 {
                hist_json.push(',');
            }
            hist_json.push_str(&format!(
                "{{\"ts_sec\":{},\"p50_us\":{:.2},\"p99_us\":{:.2},\"psi_some_avg10\":{:.2},\"psi_full_avg10\":{:.2},\"ring_occupancy_pct\":{},\"dram_saved_mb\":{:.2}}}",
                p.ts_sec, p.p50_us, p.p99_us, p.psi_some_avg10, p.psi_full_avg10, p.ring_occupancy_pct, p.dram_saved_mb
            ));
        }
        hist_json.push(']');

        let fleet_json = self.fleet.to_json();
        let fleet_trimmed = fleet_json.trim_end();
        let total_saved = self
            .decision
            .dram_bytes_saved
            .saturating_add(self.stats.dedup_bytes_saved);

        format!(
            "{{\"brand\":\"NIBBLX\",\"slogan\":\"OWN EVERY BIT.\",\"edition\":\"Sovereign Multi-Tier Fabric\",\"version\":\"4.1.0\",\"kernel_release\":\"{}\",\"has_btf\":{},\"mode\":\"{}\",\"compression_ratio\":{:.3},\
             \"stats\":{{\"pages_ingested\":{},\"pages_drained\":{},\"pages_zero_skipped\":{},\"pages_evicted_cold\":{},\"pages_faulted_in\":{},\"pages_lru_auto_evicted\":{},\"compaction_runs\":{},\"compaction_bytes_reclaimed\":{},\"ring_drops\":{},\"raw_bytes_in\":{},\"compressed_bytes_out\":{},\"dedup_hits\":{},\"dedup_bytes_saved\":{},\"ghost_reentries\":{},\"scan_bypasses\":{},\"prefetch_predictions\":{},\"encrypted_pages_written\":{},\"crypto_auth_verified\":{},\"crypto_auth_failures\":{},\"zpool_hits\":{},\"zpool_pages_resident\":{},\"zpool_bytes_used\":{},\"l2_nvme_spills\":{},\"tenant_isolation_blocks\":{},\"reap_prefetched_pages\":{},\"manifest_saves\":{},\"manifest_reloaded_pages\":{},\"ring_occupancy_pct\":{},\"backpressure_active\":{},\"io_uring_active\":{},\"uffd_syscall_available\":{},\"encryption_active\":{},\"dedup_active\":{},\"key_source\":\"{}\"}},\
             \"crypto\":{{\"cipher\":\"NIBBLX-512-2Pass-SIV-AEAD\",\"tag_bits\":128,\"key_bits\":256,\"key_source\":\"{}\",\"anti_replay_window\":{},\"fleet_signed_verified\":{},\"replays_blocked\":{},\"mac_failures\":{}}},\
             \"blackbox\":{{\"verified\":{},\"total_events\":{},\"root_hash\":\"{}\"}},\
             \"psi\":{{\"available\":{},\"some_avg10\":{:.2},\"full_avg10\":{:.2}}},\
             \"slo\":{{\"target_p99_us\":{:.2},\"max_psi_full_avg10\":{:.2},\"override_mode\":\"{}\"}},\
             \"decision\":{{\"aggressiveness\":\"{}\",\"prefetch_pages\":{},\"dram_bytes_saved\":{},\"est_100node_usd_mo\":{:.2},\"psi_throttled\":{}}},\
             \"cluster\":{{\"role\":\"{}\",\"peer_addr\":\"{}\"}},\"fleet\":{},\"alerts\":{},\"history\":{},\"audit\":{}}}\n",
            escape_json(&self.kernel_release),
            self.has_btf,
            mode_str,
            ratio,
            self.stats.pages_ingested,
            self.stats.pages_drained,
            self.stats.pages_zero_skipped,
            self.stats.pages_evicted_cold,
            self.stats.pages_faulted_in,
            self.stats.pages_lru_auto_evicted,
            self.stats.compaction_runs,
            self.stats.compaction_bytes_reclaimed,
            self.stats.ring_drops,
            self.stats.raw_bytes_in,
            self.stats.compressed_bytes_out,
            self.stats.dedup_hits,
            self.stats.dedup_bytes_saved,
            self.stats.ghost_reentries,
            self.stats.scan_bypasses,
            self.stats.prefetch_predictions,
            self.stats.encrypted_pages_written,
            self.stats.crypto_auth_verified,
            self.stats.crypto_auth_failures,
            self.stats.zpool_hits,
            self.stats.zpool_pages_resident,
            self.stats.zpool_bytes_used,
            self.stats.l2_nvme_spills,
            self.stats.tenant_isolation_blocks,
            self.stats.reap_prefetched_pages,
            self.stats.manifest_saves,
            self.stats.manifest_reloaded_pages,
            self.stats.ring_occupancy_pct,
            self.stats.backpressure_active,
            self.stats.io_uring_active,
            self.stats.uffd_syscall_available,
            self.stats.encryption_active,
            self.stats.dedup_active,
            self.stats.key_source_label(),
            self.stats.key_source_label(),
            ANTI_REPLAY_WINDOW_BITS,
            self.fleet_auth.signed_verified,
            self.fleet_auth.replays_blocked,
            self.fleet_auth.mac_failures,
            self.blackbox.verify_chain(),
            self.blackbox.total_events(),
            self.blackbox.root_hash_hex(),
            self.psi.available,
            self.psi.some_avg10,
            self.psi.full_avg10,
            self.autopilot.target_p99_us,
            self.autopilot.max_psi_full_avg10,
            self.autopilot.override_mode.as_str(),
            self.decision.aggressiveness.as_str(),
            self.decision.recommended_prefetch_pages,
            total_saved,
            self.decision.estimated_monthly_savings_usd_per_100_nodes,
            self.decision.psi_throttled,
            escape_json(&self.cluster_role),
            escape_json(self.peer_addr.as_deref().unwrap_or("none")),
            fleet_trimmed,
            self.active_alerts_json(),
            hist_json,
            self.blackbox.to_json()
        )
    }

    pub fn render_audit_ndjson(&self) -> String {
        self.blackbox.to_ndjson()
    }
}

pub fn render_prometheus(state: &ServerState) -> String {
    let fallback_val = if state.mode == RuntimeMode::UserfaultfdFallback
        || state.stats.backpressure_active != 0
    {
        1
    } else {
        0
    };
    let ratio = if state.stats.compressed_bytes_out > 0 {
        (state.stats.raw_bytes_in as f64) / (state.stats.compressed_bytes_out as f64)
    } else {
        0.0
    };
    let fleet_summary = state.fleet.summary();
    let total_saved = state
        .decision
        .dram_bytes_saved
        .saturating_add(state.stats.dedup_bytes_saved);

    format!(
        "# HELP faultplane_pages_ingested_total Total 4KiB pages ingested from bpf_fault ring\n\
         # TYPE faultplane_pages_ingested_total counter\n\
         faultplane_pages_ingested_total {}\n\
         # HELP faultplane_pages_drained_total Total 4KiB pages drained to tier store\n\
         # TYPE faultplane_pages_drained_total counter\n\
         faultplane_pages_drained_total {}\n\
         # HELP faultplane_pages_zero_skipped_total Zero pages deduplicated without disk write\n\
         # TYPE faultplane_pages_zero_skipped_total counter\n\
         faultplane_pages_zero_skipped_total {}\n\
         # HELP faultplane_zpool_hits_total Sub-5us Tier-1 L1 Compressed-RAM ZPool fault hits\n\
         # TYPE faultplane_zpool_hits_total counter\n\
         faultplane_zpool_hits_total {}\n\
         # HELP faultplane_zpool_pages_resident Current compressed pages resident in L1 ZPool\n\
         # TYPE faultplane_zpool_pages_resident gauge\n\
         faultplane_zpool_pages_resident {}\n\
         # HELP faultplane_zpool_bytes_used Current compressed bytes used in L1 ZPool RAM\n\
         # TYPE faultplane_zpool_bytes_used gauge\n\
         faultplane_zpool_bytes_used {}\n\
         # HELP faultplane_l2_nvme_spills_total L1 ZPool victims spilled to L2 SIV-Encrypted NVMe\n\
         # TYPE faultplane_l2_nvme_spills_total counter\n\
         faultplane_l2_nvme_spills_total {}\n\
         # HELP faultplane_dedup_hits_total 0xNB-KV SwissTable same-tenant cross-VM dedup hits\n\
         # TYPE faultplane_dedup_hits_total counter\n\
         faultplane_dedup_hits_total {}\n\
         # HELP faultplane_dedup_bytes_saved_total Bytes saved by same-tenant cross-VM deduplication\n\
         # TYPE faultplane_dedup_bytes_saved_total counter\n\
         faultplane_dedup_bytes_saved_total {}\n\
         # HELP faultplane_tenant_isolation_blocks_total Cross-tenant dedup attempts cryptographically isolated\n\
         # TYPE faultplane_tenant_isolation_blocks_total counter\n\
         faultplane_tenant_isolation_blocks_total {}\n\
         # HELP faultplane_reap_prefetched_pages_total Working-set pages batch-warmed via REAP prefetch\n\
         # TYPE faultplane_reap_prefetched_pages_total counter\n\
         faultplane_reap_prefetched_pages_total {}\n\
         # HELP faultplane_manifest_saves_total Crash-safe SIV-authenticated cold-tier manifest checkpoints\n\
         # TYPE faultplane_manifest_saves_total counter\n\
         faultplane_manifest_saves_total {}\n\
         # HELP faultplane_ghost_reentries_total NIBBLX-ElasticCache breakeven-gated ghost promotions\n\
         # TYPE faultplane_ghost_reentries_total counter\n\
         faultplane_ghost_reentries_total {}\n\
         # HELP faultplane_scan_bypasses_total NIBBLX-ElasticCache one-hit-wonder scan bypasses\n\
         # TYPE faultplane_scan_bypasses_total counter\n\
         faultplane_scan_bypasses_total {}\n\
         # HELP faultplane_encrypted_pages_written_total Cold pages sealed with NIBBLX-512 2-Pass SIV AEAD\n\
         # TYPE faultplane_encrypted_pages_written_total counter\n\
         faultplane_encrypted_pages_written_total {}\n\
         # HELP faultplane_crypto_auth_verified_total Cold pages decrypted and SIV-authenticated cleanly\n\
         # TYPE faultplane_crypto_auth_verified_total counter\n\
         faultplane_crypto_auth_verified_total {}\n\
         # HELP faultplane_crypto_auth_failures_total Cold pages rejected due to SIV tamper detection\n\
         # TYPE faultplane_crypto_auth_failures_total counter\n\
         faultplane_crypto_auth_failures_total {}\n\
         # HELP faultplane_fleet_replays_blocked_total Fleet heartbeat replay attempts blocked by 1024-bit window\n\
         # TYPE faultplane_fleet_replays_blocked_total counter\n\
         faultplane_fleet_replays_blocked_total {}\n\
         # HELP faultplane_blackbox_chain_verified 1 when NIBBLX BlackBox hash-chained audit log verifies intact\n\
         # TYPE faultplane_blackbox_chain_verified gauge\n\
         faultplane_blackbox_chain_verified {}\n\
         # HELP faultplane_compaction_bytes_reclaimed_total Dead log bytes reclaimed by online compaction\n\
         # TYPE faultplane_compaction_bytes_reclaimed_total counter\n\
         faultplane_compaction_bytes_reclaimed_total {}\n\
         # HELP faultplane_fallback_active 1 when userfaultfd fallback or backpressure is active\n\
         # TYPE faultplane_fallback_active gauge\n\
         faultplane_fallback_active {}\n\
         # HELP faultplane_io_uring_active 1 when Linux io_uring backend is active\n\
         # TYPE faultplane_io_uring_active gauge\n\
         faultplane_io_uring_active {}\n\
         # HELP faultplane_psi_memory_full_avg10 Linux cgroup v2 PSI memory full avg10 stall percentage\n\
         # TYPE faultplane_psi_memory_full_avg10 gauge\n\
         faultplane_psi_memory_full_avg10 {:.3}\n\
         # HELP faultplane_compression_ratio Effective snapshot/tier compression ratio\n\
         # TYPE faultplane_compression_ratio gauge\n\
         faultplane_compression_ratio {:.3}\n\
         # HELP faultplane_dram_saved_bytes Net bytes saved via zero-dedup, hybrid codec & cross-VM dedup\n\
         # TYPE faultplane_dram_saved_bytes gauge\n\
         faultplane_dram_saved_bytes {}\n\
         # HELP faultplane_alerts_active Count of currently active SRE alerts\n\
         # TYPE faultplane_alerts_active gauge\n\
         faultplane_alerts_active {}\n\
         # HELP faultplane_fleet_nodes_total Registered nodes in FaultPlane fleet\n\
         # TYPE faultplane_fleet_nodes_total gauge\n\
         faultplane_fleet_nodes_total {}\n",
        state.stats.pages_ingested,
        state.stats.pages_drained,
        state.stats.pages_zero_skipped,
        state.stats.zpool_hits,
        state.stats.zpool_pages_resident,
        state.stats.zpool_bytes_used,
        state.stats.l2_nvme_spills,
        state.stats.dedup_hits,
        state.stats.dedup_bytes_saved,
        state.stats.tenant_isolation_blocks,
        state.stats.reap_prefetched_pages,
        state.stats.manifest_saves,
        state.stats.ghost_reentries,
        state.stats.scan_bypasses,
        state.stats.encrypted_pages_written,
        state.stats.crypto_auth_verified,
        state.stats.crypto_auth_failures,
        state.fleet_auth.replays_blocked,
        if state.blackbox.verify_chain() { 1 } else { 0 },
        state.stats.compaction_bytes_reclaimed,
        fallback_val,
        state.stats.io_uring_active,
        state.psi.full_avg10,
        ratio,
        total_saved,
        state.active_alert_count(),
        fleet_summary.total_nodes
    )
}

pub fn render_dashboard_html() -> String {
    dashboard_html()
}

fn extract_header<'a>(raw_request: &'a str, name_lower: &str) -> Option<&'a str> {
    let header_block = raw_request.split("\r\n\r\n").next().unwrap_or(raw_request);
    for line in header_block.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name_lower) {
                return Some(v.trim());
            }
        }
    }
    None
}

pub fn check_bearer_auth(raw_request: &str, expected_token: &str) -> bool {
    let expected = format!("Bearer {}", expected_token);
    if let Some(val) = extract_header(raw_request, "authorization") {
        return ct_eq(val.as_bytes(), expected.as_bytes());
    }
    false
}

pub fn handle_http_request(req: &str, state: &mut ServerState) -> HttpResponse {
    let first_line = req.lines().next().unwrap_or("");
    let body_part = req.split("\r\n\r\n").nth(1).unwrap_or("");

    if first_line.starts_with("GET / ") {
        HttpResponse::text("200 OK", "text/html; charset=utf-8", render_dashboard_html())
    } else if first_line.starts_with("GET /assets/nibblx-logo.png") {
        HttpResponse::asset("image/png", NIBBLX_LOGO_PNG)
    } else if first_line.starts_with("GET /favicon.ico") {
        HttpResponse::asset("image/png", NIBBLX_ICON_PNG)
    } else if first_line.starts_with("GET /api/v1/state") {
        state.refresh_telemetry();
        HttpResponse::text("200 OK", "application/json", state.render_state_json())
    } else if first_line.starts_with("GET /metrics") {
        state.refresh_telemetry();
        HttpResponse::text("200 OK", "text/plain; version=0.0.4", render_prometheus(state))
    } else if first_line.starts_with("GET /healthz") {
        HttpResponse::text(
            "200 OK",
            "application/json",
            "{\"status\":\"ok\",\"brand\":\"NIBBLX\",\"product\":\"FaultPlane Enterprise\",\"edition\":\"Sovereign Multi-Tier Fabric\",\"version\":\"4.1.0\"}\n"
                .to_string(),
        )
    } else if first_line.starts_with("GET /api/v1/cluster/status") {
        HttpResponse::text(
            "200 OK",
            "application/json",
            format!(
                "{{\"role\":\"{}\",\"peer_addr\":\"{}\",\"version\":\"4.1.0\",\"healthy\":{}}}\n",
                escape_json(&state.cluster_role),
                escape_json(state.peer_addr.as_deref().unwrap_or("none")),
                state.stats.crypto_auth_failures == 0 && state.blackbox.verify_chain()
            ),
        )
    } else if first_line.starts_with("POST /api/v1/cluster/promote") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let prev = state.cluster_role.clone();
            state.cluster_role = "leader".to_string();
            state.push_audit("ACTION", format!("HA Failover: promoted cluster role {} -> leader", prev));
            HttpResponse::text(
                "200 OK",
                "application/json",
                format!("{{\"status\":\"promoted\",\"previous_role\":\"{}\",\"role\":\"leader\"}}\n", escape_json(&prev)),
            )
        }
    } else if first_line.starts_with("GET /api/v1/fleet") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            HttpResponse::text("200 OK", "application/json", state.fleet.to_json())
        }
    } else if first_line.starts_with("GET /api/v1/audit/verify") {
        let verified = state.blackbox.verify_chain();
        HttpResponse::text(
            "200 OK",
            "application/json",
            format!(
                "{{\"verified\":{},\"total_events\":{},\"root_hash\":\"{}\"}}\n",
                verified,
                state.blackbox.total_events(),
                state.blackbox.root_hash_hex()
            ),
        )
    } else if first_line.starts_with("GET /api/v1/audit/export") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            HttpResponse::text("200 OK", "application/x-ndjson", state.render_audit_ndjson())
        }
    } else if first_line.starts_with("POST /api/v1/control/snapshot") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let vm_id = extract_json_u32(body_part, "vm_id").unwrap_or(101);
            let vm_mb = extract_json_u32(body_part, "vm_mb").unwrap_or(8).clamp(1, 64);
            let mut fc = FirecrackerCoordinator::new(state.mode);
            match fc.run_live_snapshot(&mut state.engine, vm_id, vm_mb) {
                Ok(s) => {
                    state.push_audit(
                        "ACTION",
                        format!(
                            "Snapshot burst vm_id={} size={}MB drained={} pages (ratio {:.2}x)",
                            s.vm_id, vm_mb, s.pages_drained, s.compression_ratio
                        ),
                    );
                    state.refresh_telemetry();
                    HttpResponse::text(
                        "200 OK",
                        "application/json",
                        format!(
                            "{{\"status\":\"ok\",\"vm_id\":{},\"pages_drained\":{},\"ratio\":{:.2}}}\n",
                            s.vm_id, s.pages_drained, s.compression_ratio
                        ),
                    )
                }
                Err(e) => HttpResponse::text(
                    "500 Internal Server Error",
                    "application/json",
                    format!("{{\"error\":\"{}\"}}\n", escape_json(&e)),
                ),
            }
        }
    } else if first_line.starts_with("POST /api/v1/control/dedup-burst") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let vms = extract_json_u32(body_part, "vms").unwrap_or(4).clamp(2, 16);
            let pages = extract_json_u32(body_part, "pages").unwrap_or(64).clamp(8, 256);
            let before = state.engine.stats();
            let mut shared = [0u8; FP_PAGE_SIZE];
            let pat = b"{\"runtime\":\"nibblx-python3.12\",\"libc\":\"glibc-2.39\",\"sovereign\":\"v4-zpool\"}";
            for (i, b) in shared.iter_mut().enumerate() {
                *b = pat[i % pat.len()];
            }
            /* Same-tenant VMs (Tenant 100) deduplicate; Cross-tenant VM 699 (Tenant 200) is isolated */
            for vm_idx in 0..vms {
                let _ = state.engine.set_vm_tenant(500 + vm_idx, 100);
            }
            let _ = state.engine.set_vm_tenant(699, 200);

            for vm_idx in 0..vms {
                let vm_id = 500 + vm_idx;
                for p in 0..pages {
                    shared[0] = (p & 0xFF) as u8;
                    let vaddr = 0x8000_0000u64 + (p as u64) * (FP_PAGE_SIZE as u64);
                    let _ = state.engine.evict_cold(vm_id, vaddr, &shared);
                }
            }
            for p in 0..pages {
                shared[0] = (p & 0xFF) as u8;
                let vaddr = 0x8000_0000u64 + (p as u64) * (FP_PAGE_SIZE as u64);
                let _ = state.engine.evict_cold(699, vaddr, &shared);
            }

            let mut verified_reads = 0u32;
            for p in 0..pages.min(16) {
                let vaddr = 0x8000_0000u64 + (p as u64) * (FP_PAGE_SIZE as u64);
                if state.engine.fault_in(500, vaddr).is_ok() {
                    verified_reads += 1;
                }
            }
            let after = state.engine.stats();
            let new_hits = after.dedup_hits.saturating_sub(before.dedup_hits);
            let new_saved = after.dedup_bytes_saved.saturating_sub(before.dedup_bytes_saved);
            let new_blocks = after
                .tenant_isolation_blocks
                .saturating_sub(before.tenant_isolation_blocks);
            state.push_audit(
                "ACTION",
                format!(
                    "Tenant-Isolated Dedup + L1 ZPool Burst ({} VMs x {}p): +{} same-tenant hits (+{} KB), {} cross-tenant isolated",
                    vms,
                    pages,
                    new_hits,
                    new_saved / 1024,
                    new_blocks
                ),
            );
            state.refresh_telemetry();
            HttpResponse::text(
                "200 OK",
                "application/json",
                format!(
                    "{{\"status\":\"ok\",\"vms\":{},\"pages_per_vm\":{},\"new_dedup_hits\":{},\"new_bytes_saved\":{},\"tenant_isolation_blocks\":{},\"reads_verified\":{}}}\n",
                    vms, pages, new_hits, new_saved, new_blocks, verified_reads
                ),
            )
        }
    } else if first_line.starts_with("POST /api/v1/control/reap-prefetch") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let vm_id = extract_json_u32(body_part, "vm_id").unwrap_or(500);
            let pages = extract_json_u32(body_part, "pages").unwrap_or(64).clamp(1, 512);
            let warmed = state.engine.prefetch_batch(vm_id, 0x8000_0000u64, pages);
            state.push_audit(
                "ACTION",
                format!("REAP Batch Working-Set Prefetch vm_id={}: warmed {} pages into Tier-0 Hot-LRU", vm_id, warmed),
            );
            state.refresh_telemetry();
            HttpResponse::text(
                "200 OK",
                "application/json",
                format!("{{\"status\":\"ok\",\"vm_id\":{},\"warmed_pages\":{}}}\n", vm_id, warmed),
            )
        }
    } else if first_line.starts_with("POST /api/v1/control/checkpoint") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            match state.engine.save_manifest() {
                Ok(()) => {
                    state.push_audit(
                        "ACTION",
                        "Saved crash-safe SIV-authenticated cold-tier manifest checkpoint".to_string(),
                    );
                    state.refresh_telemetry();
                    HttpResponse::text("200 OK", "application/json", "{\"status\":\"checkpoint_saved\"}\n".to_string())
                }
                Err(rc) => HttpResponse::text(
                    "500 Internal Server Error",
                    "application/json",
                    format!("{{\"error\":\"manifest_save_failed\",\"code\":{}}}\n", rc),
                ),
            }
        }
    } else if first_line.starts_with("POST /api/v1/control/evict") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let count = extract_json_u32(body_part, "count").unwrap_or(64).clamp(1, 512);
            let mut page = [0u8; FP_PAGE_SIZE];
            for (i, b) in page.iter_mut().enumerate() {
                *b = if i < 256 { ((i * 17 + 5) & 0xFF) as u8 } else { 0 };
            }
            for i in 0..count {
                state.evict_counter += 1;
                page[0] = (state.evict_counter & 0xFF) as u8;
                let vaddr = ((i % 32) as u64) * (FP_PAGE_SIZE as u64);
                let _ = state.engine.evict_cold(200, vaddr, &page);
            }
            state.push_audit(
                "ACTION",
                format!("Evicted {} cold pages into Tier-1 L1 ZPool / Tier-2 SIV-NVMe", count),
            );
            state.refresh_telemetry();
            HttpResponse::text(
                "200 OK",
                "application/json",
                format!("{{\"status\":\"ok\",\"evicted\":{}}}\n", count),
            )
        }
    } else if first_line.starts_with("POST /api/v1/control/compact") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let reclaimed = state.engine.compact_tier();
            state.push_audit(
                "ACTION",
                format!("Crash-safe online tier compaction completed: reclaimed {} bytes", reclaimed),
            );
            state.refresh_telemetry();
            HttpResponse::text(
                "200 OK",
                "application/json",
                format!("{{\"status\":\"ok\",\"reclaimed_bytes\":{}}}\n", reclaimed),
            )
        }
    } else if first_line.starts_with("POST /api/v1/control/slo") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            if let Some(p99) = extract_json_f64(body_part, "target_p99_us") {
                state.autopilot.target_p99_us = p99.clamp(0.5, 500.0);
            }
            if let Some(psi_max) = extract_json_f64(body_part, "max_psi_full_avg10") {
                state.autopilot.max_psi_full_avg10 = psi_max.clamp(0.5, 100.0);
            }
            if let Some(ov) = extract_json_str(body_part, "override_mode")
                .and_then(|s| PolicyOverride::from_str_opt(&s))
            {
                state.autopilot.override_mode = ov;
            }
            state.push_audit(
                "ACTION",
                format!(
                    "Updated SLO policy: p99<={:.1}us, max_psi={:.1}%, mode={}",
                    state.autopilot.target_p99_us,
                    state.autopilot.max_psi_full_avg10,
                    state.autopilot.override_mode.as_str()
                ),
            );
            state.refresh_telemetry();
            HttpResponse::text("200 OK", "application/json", "{\"status\":\"ok\"}\n".to_string())
        }
    } else if first_line.starts_with("POST /api/v1/nodes/heartbeat") {
        let seq_hdr = extract_header(req, "x-nibblx-seq");
        let tag_hdr = extract_header(req, "x-nibblx-tag");
        let authed = if let (Some(seq_str), Some(tag_str)) = (seq_hdr, tag_hdr) {
            match seq_str.parse::<u64>() {
                Ok(seq) => match state
                    .fleet_auth
                    .verify_and_record(&state.api_token, seq, tag_str, body_part)
                {
                    Ok(()) => true,
                    Err(FleetAuthError::ReplayDetected) => {
                        state.push_audit("WARN", format!("Blocked replayed fleet heartbeat seq={}", seq));
                        return HttpResponse::text(
                            "409 Conflict",
                            "application/json",
                            "{\"error\":\"replay_detected\"}\n".to_string(),
                        );
                    }
                    Err(FleetAuthError::InvalidMac) => {
                        state.push_audit("WARN", "Rejected fleet heartbeat with invalid NIBBLX MAC".to_string());
                        return HttpResponse::text(
                            "401 Unauthorized",
                            "application/json",
                            "{\"error\":\"invalid_mac\"}\n".to_string(),
                        );
                    }
                },
                Err(_) => {
                    return HttpResponse::text(
                        "400 Bad Request",
                        "application/json",
                        "{\"error\":\"invalid_seq_header\"}\n".to_string(),
                    );
                }
            }
        } else {
            check_bearer_auth(req, &state.api_token)
        };

        if !authed {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else if let Some(report) = parse_heartbeat_json(body_part) {
            if !is_valid_node_id(&report.node_id) {
                return HttpResponse::text(
                    "400 Bad Request",
                    "application/json",
                    "{\"error\":\"invalid_node_id\"}\n".to_string(),
                );
            }
            let id = report.node_id.clone();
            let healthy = report.healthy;
            state.fleet.upsert_node(report);
            state.push_audit(
                if healthy { "INFO" } else { "WARN" },
                format!("Node heartbeat ingested: {} (healthy={})", id, healthy),
            );
            HttpResponse::text("200 OK", "application/json", "{\"status\":\"accepted\"}\n".to_string())
        } else {
            HttpResponse::text("400 Bad Request", "application/json", "{\"error\":\"invalid_heartbeat_json\"}\n".to_string())
        }
    } else if first_line.starts_with("DELETE /api/v1/nodes/") {
        if !check_bearer_auth(req, &state.api_token) {
            HttpResponse::text("401 Unauthorized", "application/json", "{\"error\":\"unauthorized\"}\n".to_string())
        } else {
            let path = first_line.split_whitespace().nth(1).unwrap_or("");
            let node_id = path.trim_start_matches("/api/v1/nodes/");
            if !is_valid_node_id(node_id) {
                return HttpResponse::text(
                    "400 Bad Request",
                    "application/json",
                    "{\"error\":\"invalid_node_id\"}\n".to_string(),
                );
            }
            if state.fleet.remove_node(node_id) {
                state.push_audit("ACTION", format!("Removed fleet node: {}", node_id));
                HttpResponse::text("200 OK", "application/json", "{\"status\":\"deleted\"}\n".to_string())
            } else {
                HttpResponse::text("404 Not Found", "application/json", "{\"error\":\"node_not_found\"}\n".to_string())
            }
        }
    } else {
        HttpResponse::text(
            "404 Not Found",
            "text/plain",
            "Endpoints: /, /assets/nibblx-logo.png, /favicon.ico, /metrics, /healthz, /api/v1/state, /api/v1/fleet, /api/v1/audit/{verify,export}, /api/v1/control/{snapshot,dedup-burst,reap-prefetch,checkpoint,evict,compact,slo}, /api/v1/nodes/heartbeat\n"
                .to_string(),
        )
    }
}

fn read_full_http_request(stream: &mut TcpStream) -> Result<Option<String>, &'static str> {
    let _ = stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_IO_TIMEOUT));

    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;

    loop {
        let n = match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        if buf.len() + n > MAX_HTTP_REQ_BYTES {
            return Err("413 Payload Too Large");
        }
        buf.extend_from_slice(&chunk[..n]);

        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let hdr_str = String::from_utf8_lossy(&buf[..pos + 4]);
                if let Some(cl_str) = extract_header(&hdr_str, "content-length") {
                    content_len = cl_str.parse::<usize>().unwrap_or(0);
                    if pos + 4 + content_len > MAX_HTTP_REQ_BYTES {
                        return Err("413 Payload Too Large");
                    }
                }
            }
        }
        if let Some(hend) = header_end {
            if buf.len() >= hend + content_len {
                break;
            }
        }
    }

    if buf.is_empty() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

pub fn serve_http(bind_addr: &str, state: Arc<Mutex<ServerState>>) -> Result<(), String> {
    let listener =
        TcpListener::bind(bind_addr).map_err(|e| format!("failed to bind {}: {}", bind_addr, e))?;
    println!(
        "[faultplaned] NIBBLX FaultPlane Enterprise v4.1.0 Sovereign Multi-Tier Fabric listening on http://{}",
        bind_addr
    );

    for stream_res in listener.incoming() {
        if let Ok(mut stream) = stream_res {
            let resp = match read_full_http_request(&mut stream) {
                Ok(Some(req)) => {
                    if let Ok(mut guard) = state.lock() {
                        handle_http_request(&req, &mut guard)
                    } else {
                        HttpResponse::text(
                            "500 Internal Server Error",
                            "application/json",
                            "{\"error\":\"state_lock_poisoned\"}\n".to_string(),
                        )
                    }
                }
                Ok(None) => continue,
                Err(status) => HttpResponse::text(
                    status,
                    "application/json",
                    "{\"error\":\"payload_too_large\"}\n".to_string(),
                ),
            };
            let header = format!(
                "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'\r\nConnection: close\r\n\r\n",
                resp.status,
                resp.content_type,
                resp.body.len(),
                resp.cache_control
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&resp.body);
            let _ = stream.flush();
        }
    }
    Ok(())
}

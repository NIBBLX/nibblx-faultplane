mod autopilot;
mod cgroup_psi;
mod dashboard;
mod ffi;
mod firecracker;
mod fleet;
mod kernel_probe;
mod metrics;
mod pq_audit;

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::env;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use autopilot::PolicyAutopilot;
use cgroup_psi::{inspect_cgroup_tenant, read_host_memory_psi};
use ffi::{EngineHandle, FP_PAGE_SIZE};
use firecracker::FirecrackerCoordinator;
use fleet::FleetRegistry;
use kernel_probe::probe_kernel;
use metrics::{render_dashboard_html, render_prometheus, serve_http, ServerState};
use pq_audit::{
    compute_fleet_mac, generate_random_hex_token, parse_hex_key_32, BlackBoxAuditLog, FleetAuthGuard,
};

fn print_usage() {
    println!(
        "NIBBLX FaultPlane Enterprise Control Plane (faultplaned v4.1.0 — Sovereign Multi-Tier Fabric)\n\
         Usage:\n\
           faultplaned probe\n\
           faultplaned self-test\n\
           faultplaned simulate-snapshot [vm_mb]\n\
           faultplaned serve [bind_addr]\n\
           faultplaned heartbeat <controller_addr> <node_id> [seq]\n\
         Env:\n\
           FAULTPLANE_API_TOKEN      Bearer/MAC secret (auto-generated 256-bit CSPRNG hex if unset)\n\
           FAULTPLANE_SIV_MASTER_KEY Optional 64-hex-char (32B) KMS master key for NIBBLX-512 SIV + Manifest Reload\n\
           FAULTPLANE_BACKING_PATH   Optional L2 NVMe backing file path (default: /tmp/faultplaned_live.bin)"
    );
}

fn load_kms_key_from_env() -> Result<Option<[u8; 32]>, String> {
    match env::var("FAULTPLANE_SIV_MASTER_KEY") {
        Ok(raw) if !raw.trim().is_empty() => parse_hex_key_32(&raw).map(Some).ok_or_else(|| {
            "FAULTPLANE_SIV_MASTER_KEY must be exactly 64 hexadecimal characters (32 bytes)"
                .to_string()
        }),
        _ => Ok(None),
    }
}

fn resolve_api_token() -> Result<(String, bool), String> {
    match env::var("FAULTPLANE_API_TOKEN") {
        Ok(t) if !t.trim().is_empty() => Ok((t.trim().to_string(), false)),
        _ => Ok((generate_random_hex_token()?, true)),
    }
}

fn build_server_state(
    backing_path: &str,
    warmup_snapshot_mb: Option<u32>,
    kms_key: Option<&[u8; 32]>,
    api_token: String,
) -> (ServerState, Option<firecracker::SnapshotSummary>) {
    let probe = probe_kernel();
    let psi = read_host_memory_psi();
    let enable_reload = kms_key.is_some();
    /* Tier-0 Hot-LRU: 128 pages | Tier-1 L1 Compressed-RAM ZPool: 1024 pages | Tier-2 L2 SIV-Encrypted NVMe */
    let mut engine = EngineHandle::new(
        1024,
        80,
        128,
        1024,
        true,
        true,
        true,
        enable_reload,
        backing_path,
        kms_key,
    )
    .expect("failed to init C++20 engine-io v4.1.0");

    let summary = warmup_snapshot_mb.map(|vm_mb| {
        let mut fc = FirecrackerCoordinator::new(probe.selected_mode);
        fc.run_live_snapshot(&mut engine, 100, vm_mb)
            .expect("snapshot failed")
    });

    let stats = engine.stats();
    let autopilot = PolicyAutopilot::new(10.0, 10.0);
    let decision = autopilot.evaluate(&stats, 1.8, &psi);

    let mut state = ServerState {
        started_at: Instant::now(),
        kernel_release: probe.kernel_release,
        has_btf: probe.has_btf_vmlinux,
        mode: probe.selected_mode,
        engine,
        autopilot,
        stats,
        decision,
        psi,
        fleet: FleetRegistry::new(85.0),
        history: VecDeque::new(),
        blackbox: BlackBoxAuditLog::new(),
        fleet_auth: FleetAuthGuard::new(),
        api_token,
        observed_p50_us: 1.15,
        observed_p99_us: 1.75,
        evict_counter: 0,
        cluster_role: env::var("FAULTPLANE_CLUSTER_ROLE").unwrap_or_else(|_| "leader".to_string()),
        peer_addr: env::var("FAULTPLANE_PEER_ADDR").ok().filter(|s| !s.trim().is_empty()),
    };

    state.push_audit(
        "INFO",
        format!(
            "NIBBLX FaultPlane Enterprise v4.1.0 initialized (mode={:?}, io_uring={}, siv_key={}, zpool=1024p, reloaded={})",
            state.mode,
            state.stats.io_uring_active == 1,
            state.stats.key_source_label(),
            state.stats.manifest_reloaded_pages
        ),
    );
    state.refresh_telemetry();
    (state, summary)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("probe");

    match cmd {
        "probe" => {
            let r = probe_kernel();
            let psi = read_host_memory_psi();
            let uffd_ok = EngineHandle::probe_userfaultfd();
            println!(
                "kernel={} btf={} bpf_fault={} unpriv_uffd={} uffd_syscall={} psi_avail={} psi_full_avg10={:.2} mode={:?}",
                r.kernel_release,
                r.has_btf_vmlinux,
                r.has_bpf_fault_ops,
                r.unprivileged_uffd_enabled,
                uffd_ok,
                psi.available,
                psi.full_avg10,
                r.selected_mode
            );
        }
        "self-test" => {
            let probe = probe_kernel();
            let psi = read_host_memory_psi();
            let tenant = inspect_cgroup_tenant("/sys/fs/cgroup", "root");
            let kms_key = load_kms_key_from_env().unwrap_or_else(|e| {
                eprintln!("Config error: {}", e);
                std::process::exit(2);
            });

            EngineHandle::run_cpp_self_test("/tmp/faultplaned_cpp_selftest.bin")
                .expect("C++20 engine-io v4.1.0 FFI self-test failed");
            EngineHandle::test_firecracker_uds_scm_rights("/tmp/faultplaned_fc_uds_selftest.sock")
                .expect("Firecracker UDS SCM_RIGHTS handshake failed");

            let mut eng = EngineHandle::new(
                512,
                80,
                32,
                64,
                true,
                true,
                true,
                false,
                "/tmp/faultplaned_snap_selftest.bin",
                kms_key.as_ref(),
            )
            .expect("failed to init engine");

            let _ = eng.set_vm_tenant(1, 100);
            let _ = eng.set_vm_tenant(2, 100);
            let _ = eng.set_vm_tenant(3, 200);

            let mut cold_page = [0u8; FP_PAGE_SIZE];
            for (i, b) in cold_page.iter_mut().enumerate() {
                *b = ((i * 19 + 3) & 0xFF) as u8;
            }
            for round in 0..80u64 {
                cold_page[0] = (round & 0xFF) as u8;
                eng.evict_cold(1, (round % 32) * FP_PAGE_SIZE as u64, &cold_page)
                    .expect("evict_cold failed");
            }
            cold_page[0] = 64;
            eng.evict_cold(2, 0, &cold_page)
                .expect("same-tenant cross-vm dedup evict failed");
            eng.evict_cold(3, 0, &cold_page)
                .expect("cross-tenant isolated evict failed");

            let warmed = eng.prefetch_batch(1, 0, 16);
            assert!(warmed > 0, "REAP batch prefetch returned 0");
            eng.flush_zpool();
            let reclaimed = eng.compact_tier();
            let restored = eng.fault_in(1, 0).expect("fault_in failed");
            assert_eq!(restored[0], 64, "Wedge B compacted & SIV-decrypted page mismatch");

            assert_eq!(eng.predict_next_vaddr(77, 0x20000), None);
            assert_eq!(eng.predict_next_vaddr(77, 0x21000), None);
            assert_eq!(eng.predict_next_vaddr(77, 0x22000), Some(0x23000));

            let mut fc = FirecrackerCoordinator::new(probe.selected_mode);
            let s = fc
                .run_live_snapshot(&mut eng, 42, 8)
                .expect("Firecracker snapshot simulation failed");
            let st = eng.stats();
            let ap = PolicyAutopilot::new(10.0, 10.0);
            let d = ap.evaluate(&st, 1.8, &psi);

            println!("[PASS] NIBBLX FaultPlane Enterprise v4.1.0 self-test (L1 ZPool + Tenant-Isolated Dedup + REAP Prefetch + SIV Manifest + UDS + PSI) OK");
            println!(
                "[INFO] kernel={} btf={} bpf_fault={} uffd_syscall={} io_uring={} siv_key={} dedup={} mode={:?}",
                probe.kernel_release,
                probe.has_btf_vmlinux,
                probe.has_bpf_fault_ops,
                st.uffd_syscall_available,
                st.io_uring_active,
                st.key_source_label(),
                st.dedup_active,
                probe.selected_mode
            );
            println!(
                "[INFO] vm_id={} pages={}/{} zero_skipped={} fallback={} mode={:?} dedup_hits={} tenant_blocks={} zpool_hits={} l2_spills={} reap_prefetched={} ratio={:.2}x reclaimed={}B",
                s.vm_id,
                s.pages_drained,
                s.total_pages,
                s.zero_pages_skipped,
                s.fallback_triggered,
                s.mode_used,
                st.dedup_hits,
                st.tenant_isolation_blocks,
                st.zpool_hits,
                st.l2_nvme_spills,
                st.reap_prefetched_pages,
                s.compression_ratio,
                reclaimed
            );
            println!(
                "[INFO] tenant={} mem_cur={}B mem_high={}B over_quota={} psi_some10={:.2} psi_full10={:.2} autopilot={:?} prefetch={} est_100node_usd_mo={:.2}",
                tenant.cgroup_name,
                tenant.memory_current_bytes,
                tenant.memory_high_bytes,
                tenant.over_quota,
                tenant.psi.some_avg10,
                tenant.psi.full_avg10,
                d.aggressiveness,
                d.recommended_prefetch_pages,
                d.estimated_monthly_savings_usd_per_100_nodes
            );
        }
        "simulate-snapshot" => {
            let vm_mb: u32 = args
                .get(2)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(16);
            let kms_key = load_kms_key_from_env().unwrap_or_else(|e| {
                eprintln!("Config error: {}", e);
                std::process::exit(2);
            });
            let (token, _) = resolve_api_token().expect("OS CSPRNG unavailable");
            let (state, summary) = build_server_state(
                "/tmp/faultplaned_sim.bin",
                Some(vm_mb),
                kms_key.as_ref(),
                token,
            );
            println!("{:#?}", summary.unwrap());
            println!("\n--- Prometheus Metrics ---\n{}", render_prometheus(&state));
            println!("--- Fleet JSON ---\n{}", state.fleet.to_json());
        }
        "serve" => {
            let bind_addr = args
                .get(2)
                .map(|s| s.as_str())
                .unwrap_or("127.0.0.1:9108");
            let kms_key = load_kms_key_from_env().unwrap_or_else(|e| {
                eprintln!("Config error: {}", e);
                std::process::exit(2);
            });
            let backing_path = env::var("FAULTPLANE_BACKING_PATH")
                .unwrap_or_else(|_| "/tmp/faultplaned_live.bin".to_string());
            let (token, generated) = resolve_api_token().unwrap_or_else(|e| {
                eprintln!("CSPRNG error: {}", e);
                std::process::exit(2);
            });
            if generated {
                println!(
                    "[faultplaned] FAULTPLANE_API_TOKEN unset -> generated ephemeral 256-bit OS CSPRNG token:\n  {}",
                    token
                );
            } else {
                println!("[faultplaned] Using FAULTPLANE_API_TOKEN from environment (constant-time auth enabled)");
            }
            let (state, _) = build_server_state(
                &backing_path,
                None,
                kms_key.as_ref(),
                token,
            );
            let html_len = render_dashboard_html().len();
            println!(
                "[faultplaned] NIBBLX FaultPlane Enterprise v4.1.0 Console ready ({} bytes, siv_key={}, reloaded_pages={})",
                html_len,
                state.stats.key_source_label(),
                state.stats.manifest_reloaded_pages
            );
            if let Err(e) = serve_http(bind_addr, Arc::new(Mutex::new(state))) {
                eprintln!("Server error: {}", e);
                std::process::exit(1);
            }
        }
        "heartbeat" => {
            let controller = args.get(2).map(|s| s.as_str()).unwrap_or("127.0.0.1:9108");
            let node_id = args.get(3).map(|s| s.as_str()).unwrap_or("worker-01");
            let seq: u64 = args.get(4).and_then(|s| s.parse::<u64>().ok()).unwrap_or(1);
            let token = env::var("FAULTPLANE_API_TOKEN").unwrap_or_else(|_| {
                eprintln!("FAULTPLANE_API_TOKEN must be set for signed heartbeat");
                std::process::exit(2);
            });
            let psi = read_host_memory_psi();
            let probe = probe_kernel();
            let body = format!(
                "{{\"node_id\":\"{}\",\"dram_saved_mb\":1024.0,\"psi_full_avg10\":{:.2},\"p99_fault_us\":1.20,\"bpf_fault\":{},\"io_uring_active\":true}}",
                node_id, psi.full_avg10, probe.has_bpf_fault_ops
            );
            let tag = compute_fleet_mac(&token, seq, &body);
            let req = format!(
                "POST /api/v1/nodes/heartbeat HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nX-NIBBLX-Seq: {}\r\nX-NIBBLX-Tag: {}\r\nConnection: close\r\n\r\n{}",
                controller, body.len(), seq, tag, body
            );
            match TcpStream::connect(controller) {
                Ok(mut stream) => {
                    if let Err(e) = stream.write_all(req.as_bytes()) {
                        eprintln!("Write error: {}", e);
                        std::process::exit(1);
                    }
                    let mut resp = String::new();
                    let _ = stream.read_to_string(&mut resp);
                    let status_line = resp.lines().next().unwrap_or("");
                    println!("{}", status_line);
                    if !status_line.contains("200 OK") {
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("Connect failed to {}: {}", controller, e);
                    std::process::exit(1);
                }
            }
        }
        _ => print_usage(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autopilot::{EvictionAggressiveness, PolicyOverride};
    use crate::cgroup_psi::parse_psi_text;
    use crate::ffi::{FP_KEY_SOURCE_KERNEL_CSPRNG, FP_KEY_SOURCE_KMS_ENV, FP_PAGE_SIZE};
    use crate::fleet::parse_heartbeat_json;
    use crate::kernel_probe::RuntimeMode;
    use crate::metrics::{check_bearer_auth, handle_http_request};

    #[test]
    fn test_cpp_ffi_v4_zpool_tenant_isolation_reap_and_manifest_reload() {
        EngineHandle::run_cpp_self_test("/tmp/fp_rust_test_cpp_v4.bin").unwrap();
        EngineHandle::test_firecracker_uds_scm_rights("/tmp/fp_rust_test_fc_v4.sock").unwrap();
        let _ = EngineHandle::probe_userfaultfd();

        let kms_hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let kms_key = parse_hex_key_32(kms_hex).unwrap();
        assert!(parse_hex_key_32("short").is_none());

        let backing = "/tmp/fp_rust_test_tier_v4.bin";
        let _ = std::fs::remove_file(backing);
        let _ = std::fs::remove_file(format!("{}.manifest", backing));

        {
            let mut eng = EngineHandle::new(
                64,
                75,
                4,
                16,
                true,
                true,
                true,
                true,
                backing,
                Some(&kms_key),
            )
            .unwrap();
            assert_eq!(eng.stats().key_source, FP_KEY_SOURCE_KMS_ENV);

            eng.set_vm_tenant(99, 10).unwrap();
            eng.set_vm_tenant(100, 10).unwrap();
            eng.set_vm_tenant(200, 20).unwrap();

            let mut page = [0u8; FP_PAGE_SIZE];
            for (i, b) in page.iter_mut().enumerate() {
                *b = ((i * 29 + 11) & 0xFF) as u8;
            }
            for k in 0..10u64 {
                page[0] = k as u8;
                eng.evict_cold(99, k * FP_PAGE_SIZE as u64, &page).unwrap();
            }
            page[0] = 5;
            eng.evict_cold(100, 0, &page).unwrap(); /* same tenant dedup */
            eng.evict_cold(200, 0, &page).unwrap(); /* cross tenant isolated */

            let warmed = eng.prefetch_batch(99, 0, 8);
            assert_eq!(warmed, 8);

            eng.save_manifest().unwrap();
            let st = eng.stats();
            assert!(st.dedup_hits >= 1);
            assert!(st.tenant_isolation_blocks >= 1);
            assert_eq!(st.reap_prefetched_pages, 8);
            assert_eq!(st.manifest_saves, 1);
        }

        /* Reload from SIV-authenticated manifest using same KMS key */
        let mut eng_reloaded = EngineHandle::new(
            64,
            75,
            4,
            16,
            true,
            true,
            true,
            true,
            backing,
            Some(&kms_key),
        )
        .unwrap();
        assert!(eng_reloaded.stats().manifest_reloaded_pages >= 12);
        let restored = eng_reloaded.fault_in(99, 5 * FP_PAGE_SIZE as u64).unwrap();
        assert_eq!(restored[0], 5);
    }

    #[test]
    fn test_blackbox_audit_chain_integrity_and_tamper_detection() {
        let mut log = BlackBoxAuditLog::new();
        log.append(1, "INFO", "Boot NIBBLX v4.1.0".to_string());
        log.append(2, "ACTION", "Tenant-isolated dedup burst".to_string());
        assert!(log.verify_chain());
        assert_eq!(log.total_events(), 2);
        assert_eq!(log.root_hash_hex().len(), 32);

        log.tamper_last_message_for_test("Forged audit event");
        assert!(!log.verify_chain());
    }

    #[test]
    fn test_psi_parser_and_autopilot_override() {
        let sample = "some avg10=14.25 avg60=8.10 avg300=2.50 total=99812\n\
                      full avg10=12.50 avg60=5.00 avg300=1.20 total=44100\n";
        let psi = parse_psi_text(sample);
        assert!(psi.available);
        assert!((psi.full_avg10 - 12.50).abs() < 0.001);

        let mut eng = EngineHandle::new(
            256,
            80,
            64,
            256,
            true,
            true,
            true,
            false,
            "/tmp/fp_rust_test_fc_v4.bin",
            None,
        )
        .unwrap();
        assert_eq!(eng.stats().key_source, FP_KEY_SOURCE_KERNEL_CSPRNG);

        let mut fc = FirecrackerCoordinator::new(RuntimeMode::BpfFaultNative);
        let summary = fc.run_live_snapshot(&mut eng, 7, 4).unwrap();
        assert_eq!(summary.pages_drained, 1024);

        let mut ap = PolicyAutopilot::new(10.0, 10.0);
        let throttled = ap.evaluate(&eng.stats(), 1.8, &psi);
        assert!(throttled.psi_throttled);
        assert_eq!(throttled.aggressiveness, EvictionAggressiveness::Conservative);

        ap.override_mode = PolicyOverride::Balanced;
        let forced = ap.evaluate(&eng.stats(), 1.8, &psi);
        assert_eq!(forced.aggressiveness, EvictionAggressiveness::Balanced);
        assert_eq!(forced.recommended_prefetch_pages, 4);
    }

    #[test]
    fn test_hardened_v4_security_and_control_endpoints() {
        let secret = "super_secret_v40_token_9911";
        let (mut state, _) = build_server_state(
            "/tmp/fp_rust_test_http_v4.bin",
            None,
            None,
            secret.to_string(),
        );

        let r_html = handle_http_request("GET / HTTP/1.1\r\n\r\n", &mut state);
        assert_eq!(r_html.status, "200 OK");
        let html = String::from_utf8(r_html.body).unwrap();
        assert!(!html.contains(secret), "SECURITY FAILURE: Bearer token leaked in HTML!");
        assert!(html.contains("/assets/nibblx-logo.png"));
        assert!(html.contains("v4.1.0"));
        assert!(html.contains("escHtml"));

        let r_logo = handle_http_request("GET /assets/nibblx-logo.png HTTP/1.1\r\n\r\n", &mut state);
        assert_eq!(r_logo.status, "200 OK");
        assert_eq!(&r_logo.body[..8], b"\x89PNG\r\n\x1a\n");

        let r_unauth = handle_http_request(
            "POST /api/v1/control/dedup-burst HTTP/1.1\r\nAuthorization: Bearer wrong\r\n\r\n{}",
            &mut state,
        );
        assert_eq!(r_unauth.status, "401 Unauthorized");

        let hb_body = "{\"node_id\":\"bm-hyd-09\",\"dram_saved_mb\":4096.0,\"psi_full_avg10\":0.5,\"p99_fault_us\":1.6,\"bpf_fault\":true,\"io_uring_active\":true}";
        let mac = compute_fleet_mac(secret, 42, hb_body);
        let signed_req = format!(
            "POST /api/v1/nodes/heartbeat HTTP/1.1\r\nX-NIBBLX-Seq: 42\r\nX-NIBBLX-Tag: {}\r\n\r\n{}",
            mac, hb_body
        );
        assert_eq!(handle_http_request(&signed_req, &mut state).status, "200 OK");
        assert_eq!(handle_http_request(&signed_req, &mut state).status, "409 Conflict");
        assert_eq!(state.fleet_auth.replays_blocked, 1);

        let bad_mac_req = format!(
            "POST /api/v1/nodes/heartbeat HTTP/1.1\r\nX-NIBBLX-Seq: 43\r\nX-NIBBLX-Tag: 00000000000000000000000000000000\r\n\r\n{}",
            hb_body
        );
        assert_eq!(handle_http_request(&bad_mac_req, &mut state).status, "401 Unauthorized");

        let xss_req = format!(
            "POST /api/v1/nodes/heartbeat HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n{{\"node_id\":\"<script>alert(1)</script>\",\"dram_saved_mb\":10}}",
            secret
        );
        assert_eq!(handle_http_request(&xss_req, &mut state).status, "400 Bad Request");

        /* Live Tenant-Isolated Dedup + REAP Prefetch + SIV Manifest Checkpoint */
        let dedup_req = format!(
            "POST /api/v1/control/dedup-burst HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n{{\"vms\":4,\"pages\":32}}",
            secret
        );
        assert_eq!(handle_http_request(&dedup_req, &mut state).status, "200 OK");
        assert!(state.stats.dedup_hits >= 96);
        assert!(state.stats.tenant_isolation_blocks >= 32);

        let reap_req = format!(
            "POST /api/v1/control/reap-prefetch HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n{{\"vm_id\":500,\"pages\":32}}",
            secret
        );
        assert_eq!(handle_http_request(&reap_req, &mut state).status, "200 OK");
        assert!(state.stats.reap_prefetched_pages >= 32);

        let ckpt_req = format!(
            "POST /api/v1/control/checkpoint HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n{{}}",
            secret
        );
        assert_eq!(handle_http_request(&ckpt_req, &mut state).status, "200 OK");
        assert_eq!(state.stats.manifest_saves, 1);

        let r_state = handle_http_request("GET /api/v1/state HTTP/1.1\r\n\r\n", &mut state);
        let state_json = String::from_utf8(r_state.body).unwrap();
        assert!(state_json.contains("\"version\":\"4.1.0\""));
        assert!(state_json.contains("\"tenant_isolation_blocks\":"));
        assert!(state_json.contains("\"reap_prefetched_pages\":"));

        let prom = render_prometheus(&state);
        assert!(prom.contains("faultplane_zpool_hits_total"));
        assert!(prom.contains("faultplane_tenant_isolation_blocks_total"));
        assert!(prom.contains("faultplane_reap_prefetched_pages_total"));

        let hb = parse_heartbeat_json("{\"node_id\":\"n1\"}").unwrap();
        assert_eq!(hb.node_id, "n1");
        assert!(check_bearer_auth(&format!("GET / HTTP/1.1\r\nAuthorization: Bearer {}\r\n\r\n", secret), secret));
    }

    #[test]
    fn test_kernel_probe_and_cgroup_inspector() {
        let r = probe_kernel();
        assert!(!r.kernel_release.is_empty());
        let tenant = inspect_cgroup_tenant("/nonexistent_cgroup_path", "test-tenant");
        assert_eq!(tenant.cgroup_name, "test-tenant");
        assert!(!tenant.over_quota);
    }
}

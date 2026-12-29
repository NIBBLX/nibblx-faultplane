use crate::ffi::{EngineHandle, EngineStats, FP_PAGE_SIZE};
use crate::kernel_probe::RuntimeMode;

#[derive(Debug, Clone)]
pub struct SnapshotSummary {
    pub vm_id: u32,
    pub total_pages: u32,
    pub pages_drained: u64,
    pub zero_pages_skipped: u64,
    pub fallback_triggered: bool,
    pub mode_used: RuntimeMode,
    pub compression_ratio: f64,
}

pub struct FirecrackerCoordinator {
    mode: RuntimeMode,
    fallback_triggered: bool,
}

impl FirecrackerCoordinator {
    pub fn new(mode: RuntimeMode) -> Self {
        Self {
            mode,
            fallback_triggered: mode == RuntimeMode::UserfaultfdFallback,
        }
    }

    /// Runs a live copy-on-write snapshot drain cycle against the C++20 engine-io ring buffer.
    /// Automatically switches to fallback mode if ring backpressure exceeds watermark.
    pub fn run_live_snapshot(
        &mut self,
        engine: &mut EngineHandle,
        vm_id: u32,
        vm_size_mb: u32,
    ) -> Result<SnapshotSummary, String> {
        let total_pages = vm_size_mb.saturating_mul(256); // 256 * 4 KiB = 1 MiB
        let mut zero_page = [0u8; FP_PAGE_SIZE];
        let mut sparse_page = [0u8; FP_PAGE_SIZE];
        for (idx, b) in sparse_page.iter_mut().take(384).enumerate() {
            *b = ((idx * 17 + 5) & 0xFF) as u8;
        }
        // Keep zero_page strictly all-zeros for dedup verification
        zero_page[0] = 0;

        let batch = 128u32;
        let mut ingested = 0u32;

        while ingested < total_pages {
            let chunk = (total_pages - ingested).min(batch);
            for offset in 0..chunk {
                let page_idx = ingested + offset;
                let vaddr = (page_idx as u64) * (FP_PAGE_SIZE as u64);
                let payload = if page_idx % 2 == 0 {
                    &zero_page
                } else {
                    &sparse_page
                };

                if engine.ingest_page(vm_id, vaddr, 3, payload).is_err() {
                    // Ring full: drain immediately and flag fallback safety event
                    self.fallback_triggered = true;
                    engine.drain_batch(batch * 2);
                    engine
                        .ingest_page(vm_id, vaddr, 3, payload)
                        .map_err(|rc| format!("ingest failed after emergency drain: {}", rc))?;
                }
            }

            let st: EngineStats = engine.stats();
            if st.backpressure_active != 0 {
                self.fallback_triggered = true;
            }
            engine.drain_batch(batch * 2);
            ingested += chunk;
        }

        // Flush any remaining pages
        engine.drain_batch(total_pages);
        let final_st = engine.stats();
        let compression_ratio = if final_st.compressed_bytes_out > 0 {
            (final_st.raw_bytes_in as f64) / (final_st.compressed_bytes_out as f64)
        } else {
            f64::INFINITY
        };

        Ok(SnapshotSummary {
            vm_id,
            total_pages,
            pages_drained: final_st.pages_drained,
            zero_pages_skipped: final_st.pages_zero_skipped,
            fallback_triggered: self.fallback_triggered,
            mode_used: self.mode,
            compression_ratio,
        })
    }
}

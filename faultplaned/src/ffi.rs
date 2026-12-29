use std::ffi::CString;
use std::os::raw::{c_char, c_int};
use std::ptr::NonNull;

pub const FP_PAGE_SIZE: usize = 4096;
pub const FP_KEY_SOURCE_NONE: u32 = 0;
pub const FP_KEY_SOURCE_KERNEL_CSPRNG: u32 = 1;
pub const FP_KEY_SOURCE_KMS_ENV: u32 = 2;

#[repr(C)]
struct FpEngineOpaque {
    _private: [u8; 0],
}

#[repr(C)]
struct FpEngineConfig {
    ring_capacity_pages: u32,
    backpressure_pct: u32,
    hot_lru_capacity: u32,
    zpool_capacity_pages: u32,
    enable_io_uring: u32,
    enable_encryption: u32,
    enable_cross_vm_dedup: u32,
    enable_persistent_reload: u32,
    tier_backing_path: *const c_char,
    siv_master_key: *const u8,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct EngineStats {
    pub pages_ingested: u64,
    pub pages_drained: u64,
    pub pages_zero_skipped: u64,
    pub pages_evicted_cold: u64,
    pub pages_faulted_in: u64,
    pub pages_lru_auto_evicted: u64,
    pub compaction_runs: u64,
    pub compaction_bytes_reclaimed: u64,
    pub ring_drops: u64,
    pub raw_bytes_in: u64,
    pub compressed_bytes_out: u64,
    pub drain_time_ns_total: u64,
    pub dedup_hits: u64,
    pub dedup_bytes_saved: u64,
    pub ghost_reentries: u64,
    pub scan_bypasses: u64,
    pub prefetch_predictions: u64,
    pub encrypted_pages_written: u64,
    pub crypto_auth_verified: u64,
    pub crypto_auth_failures: u64,
    pub zpool_hits: u64,
    pub zpool_pages_resident: u64,
    pub zpool_bytes_used: u64,
    pub l2_nvme_spills: u64,
    pub tenant_isolation_blocks: u64,
    pub reap_prefetched_pages: u64,
    pub manifest_saves: u64,
    pub manifest_reloaded_pages: u64,
    pub ring_occupancy_pct: u32,
    pub backpressure_active: u32,
    pub io_uring_active: u32,
    pub uffd_syscall_available: u32,
    pub encryption_active: u32,
    pub dedup_active: u32,
    pub key_source: u32,
}

impl EngineStats {
    pub fn key_source_label(&self) -> &'static str {
        match self.key_source {
            FP_KEY_SOURCE_KERNEL_CSPRNG => "kernel-csprng",
            FP_KEY_SOURCE_KMS_ENV => "kms-env",
            FP_KEY_SOURCE_NONE | _ => "disabled",
        }
    }
}

extern "C" {
    fn fp_engine_create(cfg: *const FpEngineConfig) -> *mut FpEngineOpaque;
    fn fp_engine_destroy(eng: *mut FpEngineOpaque);
    fn fp_engine_set_vm_tenant(eng: *mut FpEngineOpaque, vm_id: u32, tenant_id: u32) -> c_int;
    fn fp_engine_ingest_page(
        eng: *mut FpEngineOpaque,
        vm_id: u32,
        vaddr: u64,
        fault_type: u32,
        page_4k: *const u8,
    ) -> c_int;
    fn fp_engine_drain_batch(eng: *mut FpEngineOpaque, max_pages: u32) -> u32;
    fn fp_engine_evict_cold(
        eng: *mut FpEngineOpaque,
        vm_id: u32,
        vaddr: u64,
        page_4k: *const u8,
    ) -> c_int;
    fn fp_engine_fault_in(
        eng: *mut FpEngineOpaque,
        vm_id: u32,
        vaddr: u64,
        out_page_4k: *mut u8,
    ) -> c_int;
    fn fp_engine_prefetch_batch(
        eng: *mut FpEngineOpaque,
        vm_id: u32,
        base_vaddr: u64,
        page_count: u32,
    ) -> u32;
    fn fp_engine_flush_zpool(eng: *mut FpEngineOpaque) -> u32;
    fn fp_engine_save_manifest(eng: *mut FpEngineOpaque) -> c_int;
    fn fp_engine_compact_tier(eng: *mut FpEngineOpaque) -> u64;
    fn fp_engine_predict_next_vaddr(eng: *mut FpEngineOpaque, vm_id: u32, current_vaddr: u64)
        -> u64;
    fn fp_probe_userfaultfd() -> c_int;
    fn fp_test_firecracker_uds_scm_rights(uds_path: *const c_char) -> c_int;
    fn fp_engine_get_stats(eng: *const FpEngineOpaque, out_stats: *mut EngineStats);
    fn fp_engine_self_test(tmp_backing_path: *const c_char) -> c_int;
}

pub struct EngineHandle {
    ptr: NonNull<FpEngineOpaque>,
}

unsafe impl Send for EngineHandle {}

impl EngineHandle {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        ring_capacity_pages: u32,
        backpressure_pct: u32,
        hot_lru_capacity: u32,
        zpool_capacity_pages: u32,
        enable_io_uring: bool,
        enable_encryption: bool,
        enable_cross_vm_dedup: bool,
        enable_persistent_reload: bool,
        tier_backing_path: &str,
        siv_master_key: Option<&[u8; 32]>,
    ) -> Result<Self, String> {
        let c_path = CString::new(tier_backing_path)
            .map_err(|_| "invalid NUL byte in tier_backing_path".to_string())?;
        let key_ptr = match siv_master_key {
            Some(k) => k.as_ptr(),
            None => std::ptr::null(),
        };
        let cfg = FpEngineConfig {
            ring_capacity_pages,
            backpressure_pct,
            hot_lru_capacity,
            zpool_capacity_pages,
            enable_io_uring: if enable_io_uring { 1 } else { 0 },
            enable_encryption: if enable_encryption { 1 } else { 0 },
            enable_cross_vm_dedup: if enable_cross_vm_dedup { 1 } else { 0 },
            enable_persistent_reload: if enable_persistent_reload { 1 } else { 0 },
            tier_backing_path: c_path.as_ptr(),
            siv_master_key: key_ptr,
        };
        let raw = unsafe { fp_engine_create(&cfg) };
        NonNull::new(raw)
            .map(|ptr| Self { ptr })
            .ok_or_else(|| format!("fp_engine_create failed for path {}", tier_backing_path))
    }

    pub fn set_vm_tenant(&mut self, vm_id: u32, tenant_id: u32) -> Result<(), i32> {
        let rc = unsafe { fp_engine_set_vm_tenant(self.ptr.as_ptr(), vm_id, tenant_id) };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }

    pub fn ingest_page(
        &mut self,
        vm_id: u32,
        vaddr: u64,
        fault_type: u32,
        page: &[u8; FP_PAGE_SIZE],
    ) -> Result<(), i32> {
        let rc = unsafe {
            fp_engine_ingest_page(self.ptr.as_ptr(), vm_id, vaddr, fault_type, page.as_ptr())
        };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }

    pub fn drain_batch(&mut self, max_pages: u32) -> u32 {
        unsafe { fp_engine_drain_batch(self.ptr.as_ptr(), max_pages) }
    }

    pub fn evict_cold(
        &mut self,
        vm_id: u32,
        vaddr: u64,
        page: &[u8; FP_PAGE_SIZE],
    ) -> Result<(), i32> {
        let rc = unsafe { fp_engine_evict_cold(self.ptr.as_ptr(), vm_id, vaddr, page.as_ptr()) };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }

    pub fn fault_in(&mut self, vm_id: u32, vaddr: u64) -> Result<[u8; FP_PAGE_SIZE], i32> {
        let mut out = [0u8; FP_PAGE_SIZE];
        let rc = unsafe { fp_engine_fault_in(self.ptr.as_ptr(), vm_id, vaddr, out.as_mut_ptr()) };
        if rc == 0 { Ok(out) } else { Err(rc) }
    }

    pub fn prefetch_batch(&mut self, vm_id: u32, base_vaddr: u64, page_count: u32) -> u32 {
        unsafe { fp_engine_prefetch_batch(self.ptr.as_ptr(), vm_id, base_vaddr, page_count) }
    }

    pub fn flush_zpool(&mut self) -> u32 {
        unsafe { fp_engine_flush_zpool(self.ptr.as_ptr()) }
    }

    pub fn save_manifest(&mut self) -> Result<(), i32> {
        let rc = unsafe { fp_engine_save_manifest(self.ptr.as_ptr()) };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }

    pub fn compact_tier(&mut self) -> u64 {
        unsafe { fp_engine_compact_tier(self.ptr.as_ptr()) }
    }

    pub fn predict_next_vaddr(&mut self, vm_id: u32, current_vaddr: u64) -> Option<u64> {
        let next = unsafe { fp_engine_predict_next_vaddr(self.ptr.as_ptr(), vm_id, current_vaddr) };
        if next == 0 { None } else { Some(next) }
    }

    pub fn stats(&self) -> EngineStats {
        let mut st = EngineStats::default();
        unsafe { fp_engine_get_stats(self.ptr.as_ptr(), &mut st) };
        st
    }

    pub fn probe_userfaultfd() -> bool {
        unsafe { fp_probe_userfaultfd() == 1 }
    }

    pub fn test_firecracker_uds_scm_rights(uds_path: &str) -> Result<(), i32> {
        let c_path = CString::new(uds_path).map_err(|_| -99)?;
        let rc = unsafe { fp_test_firecracker_uds_scm_rights(c_path.as_ptr()) };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }

    pub fn run_cpp_self_test(tmp_path: &str) -> Result<(), i32> {
        let c_path = CString::new(tmp_path).map_err(|_| -99)?;
        let rc = unsafe { fp_engine_self_test(c_path.as_ptr()) };
        if rc == 0 { Ok(()) } else { Err(rc) }
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        unsafe { fp_engine_destroy(self.ptr.as_ptr()) };
    }
}

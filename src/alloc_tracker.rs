#![allow(deprecated)]
//! Counting/peak-tracking `GlobalAlloc` wrapper for exact heap measurement.
//!
//! Used by `bench-report` to measure exact retained heap bytes, peak heap bytes
//! during index construction, and allocation count for both `main` (`Vec<Translation>`)
//! and `dev/elias-fano` (`NonAsciiIndex`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct TrackingAllocator;

static TRACKING_ENABLED: AtomicBool = AtomicBool::new(false);
static CURRENT_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static TOTAL_ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, Default)]
pub struct AllocStats {
    /// Live heap bytes still allocated when measurement ended.
    pub live_bytes: usize,
    /// Peak live heap bytes reached during the measured scope.
    pub peak_bytes: usize,
    /// Total number of `alloc` / `realloc` calls during the measured scope.
    pub alloc_count: usize,
    /// Cumulative bytes requested across all allocations in the scope.
    pub total_allocated_bytes: usize,
}

#[inline]
fn record_alloc(size: usize) {
    if TRACKING_ENABLED.load(Ordering::Relaxed) {
        let prev = CURRENT_BYTES.fetch_add(size, Ordering::Relaxed);
        let now = prev + size;
        PEAK_BYTES.fetch_max(now, Ordering::Relaxed);
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        TOTAL_ALLOCATED_BYTES.fetch_add(size, Ordering::Relaxed);
    }
}

#[inline]
fn record_dealloc(size: usize) {
    if TRACKING_ENABLED.load(Ordering::Relaxed) {
        // Saturating subtract protects against deallocs of memory allocated before tracking started.
        let _ = CURRENT_BYTES.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
            Some(cur.saturating_sub(size))
        });
    }
}

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record_dealloc(layout.size());
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() && TRACKING_ENABLED.load(Ordering::Relaxed) {
            if new_size >= layout.size() {
                let diff = new_size - layout.size();
                let prev = CURRENT_BYTES.fetch_add(diff, Ordering::Relaxed);
                PEAK_BYTES.fetch_max(prev + diff, Ordering::Relaxed);
            } else {
                let diff = layout.size() - new_size;
                let _ = CURRENT_BYTES.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
                    Some(cur.saturating_sub(diff))
                });
            }
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            TOTAL_ALLOCATED_BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        new_ptr
    }
}

/// Measure heap allocations performed by `f` while returning `(result, stats)`.
///
/// NOTE: Only safe to use from a single-threaded measurement harness.
pub fn measure_alloc<T>(f: impl FnOnce() -> T) -> (T, AllocStats) {
    CURRENT_BYTES.store(0, Ordering::SeqCst);
    PEAK_BYTES.store(0, Ordering::SeqCst);
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TOTAL_ALLOCATED_BYTES.store(0, Ordering::SeqCst);
    TRACKING_ENABLED.store(true, Ordering::SeqCst);

    let val = f();

    TRACKING_ENABLED.store(false, Ordering::SeqCst);
    let stats = AllocStats {
        live_bytes: CURRENT_BYTES.load(Ordering::SeqCst),
        peak_bytes: PEAK_BYTES.load(Ordering::SeqCst),
        alloc_count: ALLOC_COUNT.load(Ordering::SeqCst),
        total_allocated_bytes: TOTAL_ALLOCATED_BYTES.load(Ordering::SeqCst),
    };
    (val, stats)
}

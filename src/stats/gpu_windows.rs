//! `[EXPERIMENTAL]` GPU readings on Windows without `nvidia-smi`: the PDH counters of the GPU engines and adapter memory
//! (any vendor), and the temperature of an AMD card through its `atiadlxx.dll` driver library. Ported from the OpenGG
//! fork (`src/stats/gpu.rs`, Lampadina17/OpenGG, MIT) minus its DXGI total memory (that needs the COM `windows` crate,
//! so the total stays unknown). The parsing and aggregation are plain functions and run on every platform; untested
//! on hardware with an AMD or Intel card.

#[cfg(any(windows, test))]
use std::collections::BTreeMap;

/// Memory below this on a card's dedicated pool marks a card that shares system memory (an integrated GPU): its
/// shared usage counts as well.
#[cfg(any(windows, test))]
const UMA_DEDICATED_LIMIT: u64 = 512 * 1024 * 1024;

/// The adapter of a `GPU Engine` instance name (`pid_1234_luid_0x00000000_0x0000F3A1_phys_0_eng_0_engtype_3D`):
/// `luid_0x00000000_0x0000F3A1_phys_0`, and the engine inside it (`eng_0_engtype_3D`).
#[cfg(any(windows, test))]
pub(super) fn parse_engine_instance(name: &str) -> Option<(&str, &str)> {
    let luid = &name[name.find("luid_")?..];
    let (adapter, engine) = luid.split_once("_eng_")?;
    adapter.contains("_phys_").then_some((adapter, engine))
}

/// The busiest adapter and its load, 0 to 100, out of `(instance, utilization)` readings of the engine counter. The
/// counter has one instance per process and engine, so the readings of an engine are added (capped at 100) before the
/// busiest engine of each adapter and then the busiest adapter are taken. Ties go to the lower adapter name.
#[cfg(any(windows, test))]
pub(super) fn busiest_adapter(readings: &[(String, f64)]) -> Option<(String, f32)> {
    let mut engines: BTreeMap<(&str, &str), f64> = BTreeMap::new();
    for (name, load) in readings {
        let Some((adapter, engine)) = parse_engine_instance(name) else {
            continue;
        };
        if load.is_finite() && *load >= 0.0 {
            *engines.entry((adapter, engine)).or_default() += load;
        }
    }
    let mut adapters: BTreeMap<&str, f64> = BTreeMap::new();
    for ((adapter, _), load) in engines {
        let busiest = adapters.entry(adapter).or_default();
        *busiest = busiest.max(load.min(100.0));
    }
    adapters
        .into_iter()
        .reduce(|best, next| if next.1 > best.1 { next } else { best })
        .map(|(adapter, load)| (adapter.to_string(), load as f32))
}

/// Used video memory of one adapter, from `(instance, bytes)` readings of `Dedicated Usage` and `Shared Usage`: the
/// dedicated pool, plus the shared one when the dedicated pool is under 512 MiB (a card that shares system memory).
/// `None` when the adapter has no dedicated reading.
#[cfg(any(windows, test))]
pub(super) fn vram_used(adapter: &str, dedicated: &[(String, f64)], shared: &[(String, f64)]) -> Option<u64> {
    let bytes = |readings: &[(String, f64)]| {
        readings
            .iter()
            .find(|(name, _)| name == adapter)
            .map(|(_, value)| value.max(0.0) as u64)
    };
    let dedicated = bytes(dedicated)?;
    Some(if dedicated < UMA_DEDICATED_LIMIT {
        dedicated + bytes(shared).unwrap_or(0)
    } else {
        dedicated
    })
}

/// One sensor of an ADL `ADLPMLogDataOutput`.
#[cfg(any(windows, test))]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct AdlSensor {
    supported: i32,
    value: i32,
}

/// ADL's sensor ids for the edge temperature and the hotspot temperature, tried in this order.
#[cfg(any(windows, test))]
const ADL_TEMP_SENSORS: [usize; 2] = [8, 28];

/// The first temperature sensor that is supported and in `0..=150` degrees.
#[cfg(any(windows, test))]
pub(super) fn pick_adl_temp(sensors: &[AdlSensor]) -> Option<f32> {
    ADL_TEMP_SENSORS.iter().find_map(|&id| {
        let sensor = sensors.get(id)?;
        (sensor.supported != 0 && (0..=150).contains(&sensor.value)).then_some(sensor.value as f32)
    })
}

#[cfg(windows)]
pub(super) use win::{Pdh, adl_temperature};

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::{Mutex, OnceLock};

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows_sys::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };

    use super::{AdlSensor, busiest_adapter, pick_adl_temp, vram_used};
    use crate::stats::gpu::GpuSnapshot;

    const ENGINE_UTILIZATION: &str = r"\GPU Engine(*)\Utilization Percentage";
    const DEDICATED_USAGE: &str = r"\GPU Adapter Memory(*)\Dedicated Usage";
    const SHARED_USAGE: &str = r"\GPU Adapter Memory(*)\Shared Usage";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A PDH query on the GPU counters, opened and primed once: a utilization reading is the change between two
    /// collections, so the first [`Pdh::sample`] after [`Pdh::open`] covers the time between them.
    pub(in crate::stats) struct Pdh {
        query: PDH_HQUERY,
        engines: PDH_HCOUNTER,
        /// Null when the machine has no such counter.
        dedicated: PDH_HCOUNTER,
        shared: PDH_HCOUNTER,
    }

    // SAFETY: a PDH query handle is not tied to the thread that opened it, and the type has no `Sync` impl, so its
    // methods run one at a time on whichever thread owns it.
    unsafe impl Send for Pdh {}

    impl Pdh {
        /// `None` when the engine counter does not exist (Windows before 10 1709, or no WDDM 2 driver).
        pub(in crate::stats) fn open() -> Option<Self> {
            let mut query: PDH_HQUERY = null_mut();
            // SAFETY: `query` is a valid out-pointer; a null data source selects the live counters.
            if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 {
                return None;
            }
            let add = |path: &str| -> PDH_HCOUNTER {
                let mut counter: PDH_HCOUNTER = null_mut();
                let path = wide(path);
                // SAFETY: `query` is open, `path` is a NUL-terminated UTF-16 string that outlives the call, and
                // `counter` is a valid out-pointer.
                let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
                if status == 0 { counter } else { null_mut() }
            };
            let engines = add(ENGINE_UTILIZATION);
            let probe = Self {
                query,
                engines,
                dedicated: add(DEDICATED_USAGE),
                shared: add(SHARED_USAGE),
            };
            if engines.is_null() {
                return None;
            }
            // SAFETY: `probe.query` is open and holds the counters added above.
            if unsafe { PdhCollectQueryData(probe.query) } != 0 {
                tracing::debug!("PDH: the priming collection failed; the first GPU reading may be empty");
            }
            Some(probe)
        }

        /// The busiest adapter's load and used video memory; the total stays `None` (it needs DXGI).
        pub(in crate::stats) fn sample(&self) -> Option<GpuSnapshot> {
            // SAFETY: `self.query` is open for the lifetime of `self`.
            if unsafe { PdhCollectQueryData(self.query) } != 0 {
                return None;
            }
            let (adapter, load) = busiest_adapter(&counter_array(self.engines)?)?;
            let memory = |counter: PDH_HCOUNTER| {
                if counter.is_null() {
                    Vec::new()
                } else {
                    counter_array(counter).unwrap_or_default()
                }
            };
            Some(GpuSnapshot {
                load_percent: Some(load),
                vram_used_bytes: vram_used(&adapter, &memory(self.dedicated), &memory(self.shared)),
                ..GpuSnapshot::default()
            })
        }
    }

    impl Drop for Pdh {
        fn drop(&mut self) {
            // SAFETY: `self.query` is open and closed only here; closing it frees its counters too.
            if unsafe { PdhCloseQuery(self.query) } != 0 {
                tracing::debug!("PDH: closing the query failed");
            }
        }
    }

    /// Every `(instance, value)` of a wildcard counter, or `None` when PDH has no data or fails.
    fn counter_array(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        // A process may start between the size query and the read: PDH then wants more room, so ask once more.
        (0..2).find_map(|_| counter_array_once(counter))
    }

    fn counter_array_once(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        let (mut bytes, mut count) = (0u32, 0u32);
        // SAFETY: a null buffer with a zero size asks PDH for the size it needs; `bytes` and `count` are valid
        // out-pointers and `counter` is a counter of an open query.
        let status =
            unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, null_mut()) };
        if status != PDH_MORE_DATA {
            return None;
        }
        // `u64` units keep the buffer 8-byte aligned, as the items need.
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY: `buffer` holds at least `bytes` bytes, as PDH asked, and is aligned for the items.
        let status = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items) };
        if status != 0 {
            return None;
        }
        // SAFETY: after a successful call PDH has written `count` items at the start of `buffer`, and each `szName`
        // points at a NUL-terminated UTF-16 string inside the same buffer, which stays alive until this function ends.
        let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
        Some(
            items
                .iter()
                // PDH_CSTATUS_VALID_DATA (0) and PDH_CSTATUS_NEW_DATA (1).
                .filter(|item| item.FmtValue.CStatus <= 1)
                .map(|item| {
                    // SAFETY: `szName` is a NUL-terminated string inside `buffer` (see above).
                    let name = unsafe {
                        let mut len = 0;
                        while *item.szName.add(len) != 0 {
                            len += 1;
                        }
                        String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, len))
                    };
                    // SAFETY: the counter was read with `PDH_FMT_DOUBLE`, so the double member is the one set.
                    (name, unsafe { item.FmtValue.Anonymous.doubleValue })
                })
                .collect(),
        )
    }

    /// ADL's `ADLPMLogDataOutput`: `size` then 256 sensors.
    #[repr(C)]
    struct PmLogOutput {
        size: i32,
        sensors: [AdlSensor; 256],
    }

    type MallocFn = unsafe extern "system" fn(i32) -> *mut c_void;
    type CreateFn = unsafe extern "C" fn(MallocFn, i32, *mut *mut c_void) -> i32;
    type CountFn = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
    type PmLogFn = unsafe extern "C" fn(*mut c_void, i32, *mut PmLogOutput) -> i32;

    /// ADL's allocator callback: it only has to return memory ADL can free.
    unsafe extern "system" fn adl_malloc(size: i32) -> *mut c_void {
        // SAFETY: `malloc` has no preconditions; a negative size becomes a huge request and returns null.
        unsafe { libc::malloc(size as usize) }
    }

    struct Adl {
        context: *mut c_void,
        count: CountFn,
        pm_log: PmLogFn,
    }

    // SAFETY: the context is an opaque ADL handle that is only ever passed back to ADL, and `adl_temperature` is the
    // only user, one thread at a time behind the `Mutex` in `ADL`; ADL's 2-suffixed calls take their state from the
    // context, not from the calling thread.
    unsafe impl Send for Adl {}

    impl Adl {
        /// `None` when the AMD driver library is absent or does not answer.
        fn load() -> Option<Self> {
            let name = wide("atiadlxx.dll");
            // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call; the file handle is null as
            // the API requires, and the flag keeps the search to System32, where the driver installs the library.
            let module: HMODULE = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if module.is_null() {
                return None;
            }
            let symbol = |name: &std::ffi::CStr| {
                // SAFETY: `module` is a loaded library and `name` is NUL-terminated.
                unsafe { GetProcAddress(module, name.as_ptr().cast()) }
            };
            // SAFETY: each target type is the C signature of the export it is named for (ADL SDK, `adl_sdk.h`); a
            // function pointers have one size, and `symbol(..)?` already unwrapped the `Option`.
            let (create, count, pm_log) = unsafe {
                (
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateFn>(symbol(
                        c"ADL2_Main_Control_Create",
                    )?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, CountFn>(symbol(
                        c"ADL2_Adapter_NumberOfAdapters_Get",
                    )?),
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, PmLogFn>(symbol(
                        c"ADL2_New_QueryPMLogData_Get",
                    )?),
                )
            };
            let mut context: *mut c_void = null_mut();
            // SAFETY: `create` is ADL2_Main_Control_Create; the callback and the out-pointer are valid; 1 lists only
            // connected adapters.
            (unsafe { create(adl_malloc, 1, &mut context) } == 0).then_some(Self { context, count, pm_log })
        }
    }

    static ADL: OnceLock<Option<Mutex<Adl>>> = OnceLock::new();

    /// The temperature of an AMD card, `None` without the driver library or a sensor in range. shortcut: reads the
    /// first adapter index that answers, `0..count`, though ADL's adapter indices (from `ADL2_Adapter_AdapterInfo_Get`)
    /// need not be contiguous; without DXGI we cannot tell whether exactly one AMD adapter is installed, so a second
    /// AMD card is not told apart. Upgrade when the `windows` crate comes in for the total memory.
    pub(in crate::stats) fn adl_temperature() -> Option<f32> {
        let adl = ADL.get_or_init(|| Adl::load().map(Mutex::new)).as_ref()?.lock().ok()?;
        let mut adapters = 0i32;
        // SAFETY: `count` is ADL2_Adapter_NumberOfAdapters_Get, `context` came from ADL2_Main_Control_Create and
        // `adapters` is a valid out-pointer.
        if unsafe { (adl.count)(adl.context, &mut adapters) } != 0 {
            return None;
        }
        (0..adapters.clamp(0, 16)).find_map(|index| {
            let mut output = PmLogOutput {
                size: std::mem::size_of::<PmLogOutput>() as i32,
                sensors: [AdlSensor::default(); 256],
            };
            // SAFETY: `pm_log` is ADL2_New_QueryPMLogData_Get; `output` is a zeroed `ADLPMLogDataOutput` of the size
            // it states, live for the call.
            (unsafe { (adl.pm_log)(adl.context, index, &mut output) } == 0)
                .then(|| pick_adl_temp(&output.sensors))
                .flatten()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(name: &str, load: f64) -> (String, f64) {
        (name.to_string(), load)
    }

    const A: &str = "luid_0x00000000_0x0000F3A1_phys_0";
    const B: &str = "luid_0x00000000_0x0000F3B2_phys_0";

    #[test]
    fn an_engine_instance_names_its_adapter_and_engine() {
        assert_eq!(
            parse_engine_instance("pid_1234_luid_0x00000000_0x0000F3A1_phys_0_eng_3_engtype_3D"),
            Some((A, "3_engtype_3D"))
        );
        assert_eq!(
            parse_engine_instance("luid_0x0_0x1_phys_2_eng_0_engtype_Copy").map(|(a, _)| a),
            Some("luid_0x0_0x1_phys_2")
        );
        assert_eq!(parse_engine_instance("_Total"), None);
        assert_eq!(parse_engine_instance("pid_1_luid_0x0_0x1_eng_0_engtype_3D"), None);
        assert_eq!(parse_engine_instance(""), None);
    }

    #[test]
    fn processes_add_up_per_engine_and_the_busiest_engine_of_the_busiest_adapter_wins() {
        let readings = [
            reading(&format!("pid_1_{A}_eng_0_engtype_3D"), 30.0),
            reading(&format!("pid_2_{A}_eng_0_engtype_3D"), 25.0),
            reading(&format!("pid_2_{A}_eng_1_engtype_Copy"), 40.0),
            reading(&format!("pid_3_{B}_eng_0_engtype_3D"), 10.0),
        ];
        // Adapter A: engine 0 is 55 (two processes), engine 1 is 40; adapter B: 10.
        assert_eq!(busiest_adapter(&readings), Some((A.to_string(), 55.0)));
    }

    #[test]
    fn a_sum_over_100_is_capped_and_junk_readings_are_ignored() {
        let readings = [
            reading(&format!("pid_1_{A}_eng_0_engtype_3D"), 80.0),
            reading(&format!("pid_2_{A}_eng_0_engtype_3D"), 70.0),
            reading(&format!("pid_3_{B}_eng_0_engtype_3D"), f64::NAN),
            reading(&format!("pid_3_{B}_eng_1_engtype_3D"), -5.0),
            reading("_Total", 99.0),
        ];
        assert_eq!(busiest_adapter(&readings), Some((A.to_string(), 100.0)));
        assert_eq!(busiest_adapter(&[reading("_Total", 99.0)]), None);
        assert_eq!(busiest_adapter(&[]), None);
    }

    #[test]
    fn equal_adapters_go_to_the_lower_name() {
        let readings = [
            reading(&format!("pid_1_{B}_eng_0_engtype_3D"), 20.0),
            reading(&format!("pid_1_{A}_eng_0_engtype_3D"), 20.0),
        ];
        assert_eq!(busiest_adapter(&readings), Some((A.to_string(), 20.0)));
    }

    #[test]
    fn video_memory_is_the_dedicated_pool_and_adds_the_shared_one_on_a_shared_memory_card() {
        const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
        let dedicated = [reading(A, 6.0 * GIB), reading(B, 128.0 * 1024.0 * 1024.0)];
        let shared = [reading(A, 1.0 * GIB), reading(B, 2.0 * GIB)];
        assert_eq!(vram_used(A, &dedicated, &shared), Some((6.0 * GIB) as u64));
        assert_eq!(
            vram_used(B, &dedicated, &shared),
            Some((2.0 * GIB + 128.0 * 1024.0 * 1024.0) as u64)
        );
        assert_eq!(vram_used("luid_0x0_0x9_phys_0", &dedicated, &shared), None);
        assert_eq!(vram_used(B, &dedicated, &[]), Some(128 * 1024 * 1024));
    }

    #[test]
    fn the_adl_temperature_is_the_edge_sensor_then_the_hotspot_in_range() {
        let mut sensors = [AdlSensor::default(); 256];
        assert_eq!(pick_adl_temp(&sensors), None);
        sensors[28] = AdlSensor {
            supported: 1,
            value: 83,
        };
        assert_eq!(pick_adl_temp(&sensors), Some(83.0));
        sensors[8] = AdlSensor {
            supported: 1,
            value: 61,
        };
        assert_eq!(pick_adl_temp(&sensors), Some(61.0));
        // An unsupported or out-of-range edge sensor falls through to the hotspot.
        sensors[8] = AdlSensor {
            supported: 0,
            value: 61,
        };
        assert_eq!(pick_adl_temp(&sensors), Some(83.0));
        sensors[8] = AdlSensor {
            supported: 1,
            value: 151,
        };
        sensors[28] = AdlSensor {
            supported: 1,
            value: -1,
        };
        assert_eq!(pick_adl_temp(&sensors), None);
        assert_eq!(pick_adl_temp(&[]), None);
    }
}

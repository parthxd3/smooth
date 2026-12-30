//! How busy the graphics card is. Windows counts it for each program; asking is not free, so only a panel that shows it does.
use crate::stats::Gpu;
use windows::core::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::*;

pub struct Meter {
    query: PDH_HQUERY,
    load: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    total: u64,
}
unsafe impl Send for Meter {}
impl Meter {
    pub fn new() -> Option<Meter> {
        unsafe {
            let mut m = Meter { query: PDH_HQUERY::default(), load: PDH_HCOUNTER::default(), memory: PDH_HCOUNTER::default(), total: memory()? };
            if PdhOpenQueryW(None, 0, &mut m.query) != 0 {
                return None;
            }
            // From here on letting go of `m` closes the query.
            if PdhAddEnglishCounterW(m.query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut m.load) != 0 {
                return None;
            }
            let _ = PdhAddEnglishCounterW(m.query, w!("\\GPU Adapter Memory(*)\\Dedicated Usage"), 0, &mut m.memory);
            PdhCollectQueryData(m.query);
            Some(m)
        }
    }
    /// Since the last look.
    pub fn read(&mut self) -> Gpu {
        unsafe { PdhCollectQueryData(self.query) };
        let load = all(self.load);
        let used = all(self.memory).into_iter().map(|x| x.1).fold(0.0, f64::max);
        Gpu { load: smooth_core::clip::gpu_load(load.iter().map(|(n, v)| (n.as_str(), *v))), used: used as u64, total: self.total }
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
/// The memory of the largest card.
fn memory() -> Option<u64> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok()).filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).map(|d| d.DedicatedVideoMemory as u64).max()
    }
}
fn all(c: PDH_HCOUNTER) -> Vec<(String, f64)> {
    unsafe {
        let (mut bytes, mut n) = (0, 0);
        PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut n, None);
        if bytes == 0 {
            return vec![];
        }
        // Names follow the list in the same buffer, and it wants to be aligned like the list.
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
        let list = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut n, Some(list)) != 0 {
            return vec![];
        }
        std::slice::from_raw_parts(list, n as usize).iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_graphics_card_can_be_read_or_is_not_there() {
        let Some(mut m) = Meter::new() else { return };
        std::thread::sleep(std::time::Duration::from_millis(200));
        let t = std::time::Instant::now();
        let g = m.read();
        println!("{g:?} in {:?}", t.elapsed());
        assert!((0.0..=1.0).contains(&g.load));
    }
}

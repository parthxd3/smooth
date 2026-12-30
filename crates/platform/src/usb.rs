//! Drives that can be unplugged: which there are, and letting go of one safely.
use crate::stats::ask;
use crate::util::text;
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Storage::FileSystem::{GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::EventLog::*;
use windows::Win32::System::Ioctl::{GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Where its volumes are. A stick has one, a large disk may have several.
    pub letters: Vec<char>,
    pub name: String,
    /// What is unplugged: the device above the disk.
    device: u32,
}

/// The devices of disks that hang on USB, and the numbers of those disks.
fn disks() -> Vec<(u32, u32)> {
    unsafe {
        let mut n = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &GUID_DEVINTERFACE_DISK, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_DISK, None, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        b.split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .filter_map(|path| {
                // `\\?\usbstor#disk&ven…#serial#{…}` is the device `usbstor\disk&ven…\serial`.
                let id = path.trim_start_matches(r"\\?\").rsplit_once('#')?.0.replace('#', "\\");
                let (mut disk, mut above) = (0, 0);
                if CM_Locate_DevNodeW(&mut disk, &HSTRING::from(id), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS || CM_Get_Parent(&mut above, disk, 0) != CR_SUCCESS {
                    return None;
                }
                let mut name = [0u16; 260];
                // Anything else, such as the disk Windows is on, is not for unplugging.
                if CM_Get_Device_IDW(above, &mut name, 0) != CR_SUCCESS || !text(&name).to_ascii_uppercase().starts_with(r"USB\") {
                    return None;
                }
                Some((above, ask::<STORAGE_DEVICE_NUMBER>(&path, IOCTL_STORAGE_GET_DEVICE_NUMBER)?.DeviceNumber))
            })
            .collect()
    }
}

/// Those that are plugged in now.
pub fn drives() -> Vec<Drive> {
    let disks = disks();
    if disks.is_empty() {
        return vec![];
    }
    let mut out: Vec<Drive> = vec![];
    let there = unsafe { GetLogicalDrives() };
    for letter in (0..26u8).filter(|i| there & 1 << i != 0).map(|i| (b'A' + i) as char) {
        let Some(n) = ask::<STORAGE_DEVICE_NUMBER>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_DEVICE_NUMBER) else { continue };
        let Some((device, _)) = disks.iter().find(|d| d.1 == n.DeviceNumber) else { continue };
        let mut label = [0u16; 261];
        // A reader without a card in it has a letter too.
        if unsafe { GetVolumeInformationW(&HSTRING::from(format!("{letter}:\\")), Some(&mut label), None, None, None, None) }.is_err() {
            continue;
        }
        match out.iter_mut().find(|d| d.device == *device) {
            Some(d) => d.letters.push(letter),
            None => out.push(Drive { letters: vec![letter], name: text(&label), device: *device }),
        }
    }
    out
}

/// Let go of it. If something still uses it, the names of the programs as far as Windows knows them.
pub fn eject(d: &Drive) -> std::result::Result<(), Vec<String>> {
    let (mut veto, mut by) = (PNP_VETO_TYPE::default(), [0u16; 260]);
    // Given somewhere to put its reasons, Windows does not show a window of its own.
    if unsafe { CM_Request_Device_EjectW(d.device, Some(&mut veto), Some(&mut by), 0) } == CR_SUCCESS && veto == PNP_VETO_TYPE::default() {
        return Ok(());
    }
    // The log is written a moment later.
    std::thread::sleep(std::time::Duration::from_millis(250));
    Err(holders())
}

/// Windows writes down which program kept a drive from being removed.
fn holders() -> Vec<String> {
    let query = w!("*[System[Provider[@Name='Microsoft-Windows-Kernel-PnP'] and (EventID=225) and TimeCreated[timediff(@SystemTime) <= 8000]]]");
    let mut out: Vec<String> = vec![];
    unsafe {
        let Ok(found) = EvtQuery(None, w!("System"), query, EvtQueryChannelPath.0 | EvtQueryReverseDirection.0) else { return out };
        let (mut events, mut n) = ([0isize; 8], 0u32);
        if EvtNext(found, &mut events, 1000, 0, &mut n).is_ok() {
            for e in events[..n as usize].iter().map(|e| EVT_HANDLE(*e)) {
                let (mut b, mut used, mut count) = (vec![0u16; 8192], 0u32, 0u32);
                if EvtRender(None, e, EvtRenderEventXml.0, (b.len() * 2) as u32, Some(b.as_mut_ptr() as _), &mut used, &mut count).is_ok() {
                    out.extend(holder(&text(&b)));
                }
                let _ = EvtClose(e);
            }
        }
        let _ = EvtClose(found);
    }
    out.sort();
    out.dedup();
    out
}
/// The program in one entry of the log: `<Data Name='ProcessName'>\Device\HarddiskVolume3\…\notepad.exe</Data>`.
fn holder(xml: &str) -> Option<String> {
    let at = xml.find("Name='ProcessName'").or_else(|| xml.find("Name=\"ProcessName\""))?;
    let path = xml[at..].split_once('>')?.1.split('<').next()?;
    let name = path.rsplit('\\').next()?.trim();
    (!name.is_empty()).then(|| crate::util::file_stem(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_log_names_the_program() {
        let x = r"<Event><EventData><Data Name='ProcessNameLength'>52</Data><Data Name='ProcessName'>\Device\HarddiskVolume3\Windows\System32\notepad.exe</Data></EventData></Event>";
        assert_eq!(holder(x).as_deref(), Some("notepad"));
        assert_eq!(holder("<Event/>"), None);
    }
    #[test]
    #[ignore = "looks at the drives of this computer, and changes nothing"]
    fn drives_of_this_computer() {
        let t = std::time::Instant::now();
        let d = drives();
        println!("{d:?} in {:?}; {:?}", t.elapsed(), holders());
        assert!(d.iter().all(|d| !d.letters.contains(&'C')));
    }
}

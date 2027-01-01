//! Whether something that is connected by Bluetooth is being charged. Windows itself only knows how full it is.
//! The questions are only asked; nothing on a device is changed.
use smooth_core::charge::{features, power_state, Power};
use std::collections::HashSet;
use std::sync::Mutex;
use windows::core::*;
use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Bluetooth::*;
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::IO::*;

/// Those that were asked once and have no such thing. They are left alone.
static MUTE: Mutex<Option<HashSet<String>>> = Mutex::new(None);
fn mute(id: &str) -> bool {
    MUTE.lock().unwrap().as_ref().is_some_and(|m| m.contains(id))
}
fn silence(id: &str) {
    MUTE.lock().unwrap().get_or_insert_default().insert(id.into());
}

/// The way Bluetooth has for it, "Battery Level Status". Only for devices that are connected.
pub fn official(id: &str) -> Option<bool> {
    const STATUS: GUID = GUID::from_u128(0x00002bed_0000_1000_8000_00805f9b34fb);
    if mute(id) {
        return None;
    }
    let ask = || -> Result<Option<Vec<u8>>> {
        let d = BluetoothLEDevice::FromIdAsync(&HSTRING::from(id))?.join()?;
        let services = d.GetGattServicesForUuidAsync(GattServiceUuids::Battery()?)?.join()?;
        if services.Status()? != GattCommunicationStatus::Success {
            return Err(E_FAIL.into());
        }
        for s in services.Services()? {
            let all = s.GetCharacteristicsForUuidAsync(STATUS)?.join()?;
            if all.Status()? != GattCommunicationStatus::Success {
                return Err(E_FAIL.into());
            }
            for c in all.Characteristics()? {
                let r = c.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)?.join()?;
                if r.Status()? == GattCommunicationStatus::Success {
                    let b = r.Value()?;
                    let mut v = vec![0u8; b.Length()? as usize];
                    DataReader::FromBuffer(&b)?.ReadBytes(&mut v)?;
                    return Ok(Some(v));
                }
            }
        }
        Ok(None)
    };
    match ask() {
        Ok(Some(v)) => power_state(&v),
        Ok(None) => {
            silence(id);
            None
        }
        // Out of reach just now.
        Err(_) => None,
    }
}

struct Hid {
    file: HANDLE,
    event: HANDLE,
    reads: usize,
}
impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.file);
            let _ = CloseHandle(self.event);
        }
    }
}
/// Long reports, and the device itself rather than one behind a receiver.
const LONG: u8 = 0x11;
const SELF: u8 = 0xff;
/// Tells our answers from those for other programs.
const US: u8 = 0x0b;
const WAIT: u32 = 600;

impl Hid {
    /// `Ok(None)`: something else. An error: not now.
    fn open(path: &str) -> Result<Option<Hid>> {
        let p = HSTRING::from(path);
        unsafe {
            let open = |access: u32, flags| CreateFileW(PCWSTR(p.as_ptr()), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, flags, None);
            let look = open(0, FILE_FLAGS_AND_ATTRIBUTES(0))?;
            let caps = Self::caps(look);
            let _ = CloseHandle(look);
            let Some(caps) = caps.filter(|c| matches!(c.UsagePage, 0xff43 | 0xff00) && c.OutputReportByteLength == 20 && c.InputReportByteLength >= 20) else { return Ok(None) };
            let file = open(GENERIC_READ.0 | GENERIC_WRITE.0, FILE_FLAG_OVERLAPPED)?;
            let event = CreateEventW(None, true, false, None).inspect_err(|_| {
                let _ = CloseHandle(file);
            })?;
            Ok(Some(Hid { file, event, reads: caps.InputReportByteLength as usize }))
        }
    }
    /// Of a device by Logitech.
    unsafe fn caps(h: HANDLE) -> Option<HIDP_CAPS> {
        unsafe {
            let mut a = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
            if !HidD_GetAttributes(h, &mut a) || a.VendorID != 0x046d {
                return None;
            }
            let mut data = PHIDP_PREPARSED_DATA::default();
            if !HidD_GetPreparsedData(h, &mut data) {
                return None;
            }
            let mut caps = HIDP_CAPS::default();
            let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
            let _ = HidD_FreePreparsedData(data);
            ok.then_some(caps)
        }
    }
    /// One transfer that does not wait for ever. The buffer stays until Windows is done with it.
    fn transfer(&self, b: &mut [u8], write: bool) -> Option<usize> {
        unsafe {
            let mut o = OVERLAPPED { hEvent: self.event, ..Default::default() };
            let started = if write { WriteFile(self.file, Some(&*b), None, Some(&mut o)) } else { ReadFile(self.file, Some(b), None, Some(&mut o)) };
            if let Err(e) = started {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return None;
                }
            }
            if WaitForSingleObject(self.event, WAIT) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.file, Some(&o));
            }
            let mut n = 0;
            GetOverlappedResult(self.file, &o, &mut n, true).ok().map(|_| n as usize)
        }
    }
    /// What a function of a feature answers, without what stands before it.
    fn ask(&self, feature: u8, function: u8, with: &[u8]) -> Option<Vec<u8>> {
        let mut out = [0u8; 20];
        let call = function << 4 | US;
        out[..4].copy_from_slice(&[LONG, SELF, feature, call]);
        out[4..4 + with.len()].copy_from_slice(with);
        self.transfer(&mut out, true)?;
        // Other reports can come first, such as movements of the wheel.
        for _ in 0..12 {
            let mut b = vec![0u8; self.reads];
            let n = self.transfer(&mut b, false)?;
            if n < 20 || b[0] != LONG {
                continue;
            }
            if b[2] == 0xff && b[3] == feature && b[4] == call {
                return None;
            }
            if b[2] == feature && b[3] == call {
                return Some(b[4..20].to_vec());
            }
        }
        None
    }
    /// Where a feature is on this device. 0 is the list itself, so it also means that there is none.
    fn index(&self, feature: u16) -> Option<u8> {
        self.ask(0, 0, &feature.to_be_bytes()).map(|a| a[0]).filter(|i| *i != 0)
    }
    fn name(&self) -> Option<String> {
        let i = self.index(features::NAME)?;
        let long = self.ask(i, 0, &[])?[0].min(64) as usize;
        let mut name = vec![];
        while name.len() < long {
            let part = self.ask(i, 1, &[name.len() as u8])?;
            name.extend(part.into_iter().take((long - name.len()).min(16)));
        }
        Some(String::from_utf8_lossy(&name).trim_matches(['\0', ' ']).to_string())
    }
    fn power(&self) -> Option<Power> {
        if let Some(i) = self.index(features::UNIFIED) {
            return smooth_core::charge::unified(&self.ask(i, 1, &[])?);
        }
        smooth_core::charge::older(&self.ask(self.index(features::LEVEL)?, 0, &[])?)
    }
}

/// Mice and keyboards by Logitech that are connected by Bluetooth, asked in their own language: name and state.
pub fn logitech() -> Vec<(String, Power)> {
    let mut out = vec![];
    for path in interfaces().into_iter().filter(|p| !mute(p)) {
        let h = match Hid::open(&path) {
            Ok(Some(h)) => h,
            Ok(None) => {
                silence(&path);
                continue;
            }
            Err(_) => continue,
        };
        // One that is asleep does not answer, and is asked again the next time.
        if let (Some(p), Some(name)) = (h.power(), h.name()) {
            out.push((name, p));
        }
    }
    out
}
/// Everything for input that is connected by Bluetooth LE.
fn interfaces() -> Vec<String> {
    unsafe {
        let class = HidD_GetHidGuid();
        let mut n = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &class, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&class, None, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).filter(|p| p.to_lowercase().contains("{00001812-")).collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn nobody_there_is_no_trouble() {
        assert!(super::official("nothing like this").is_none());
        // Whatever is connected here, it only has to come back.
        for (name, _) in super::logitech() {
            assert!(!name.is_empty());
        }
    }
}

//! The connected USB devices, and taking one out safely.
use std::thread;
use windows::core::{w, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{DEVPKEY_Device_BusReportedDeviceDesc, DEVPROPTYPE};

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    /// The number Windows gave it, if it should be ejected before it is unplugged.
    pub ejects: Option<u32>,
}

/// What Windows knows of a device.
struct Known {
    id: String,
    service: String,
    reported_name: String,
    name: String,
    capabilities: u32,
}

pub fn connected() -> Vec<Device> {
    let mut found = vec![];
    unsafe {
        let Ok(all) = SetupDiGetClassDevsW(None, w!("USB"), None, DIGCF_PRESENT | DIGCF_ALLCLASSES) else {
            return found;
        };
        for i in 0.. {
            let mut device = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInfo(all, i, &mut device).is_err() {
                break;
            }
            let mut id = [0u16; 512];
            let _ = SetupDiGetDeviceInstanceIdW(all, &device, Some(&mut id), None);
            let property = |which| {
                let mut bytes = [0u8; 1024];
                let _ = SetupDiGetDeviceRegistryPropertyW(all, &device, which, None, Some(&mut bytes), None);
                bytes
            };
            let mut reported = [0u8; 1024];
            let _ = SetupDiGetDevicePropertyW(
                all,
                &device,
                &DEVPKEY_Device_BusReportedDeviceDesc,
                &mut DEVPROPTYPE::default(),
                Some(&mut reported),
                None,
                0,
            );
            let name = Some(text(&property(SPDRP_FRIENDLYNAME)))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| text(&property(SPDRP_DEVICEDESC)));
            let [a, b, c, d, ..] = property(SPDRP_CAPABILITIES);
            let known = Known {
                id: PCWSTR(id.as_ptr()).to_string().unwrap_or_default(),
                service: text(&property(SPDRP_SERVICE)),
                reported_name: text(&reported),
                name,
                capabilities: u32::from_le_bytes([a, b, c, d]),
            };
            found.extend(shown_as(known, device.DevInst));
        }
        let _ = SetupDiDestroyDeviceInfoList(all);
    }
    found.sort_by_key(|device| (device.ejects.is_none(), device.name.to_lowercase()));
    found
}

/// None for hubs, and for the parts of a device that is in the list itself.
fn shown_as(known: Known, number: u32) -> Option<Device> {
    const REMOVABLE: u32 = 4;
    const MAY_BE_PULLED_OUT: u32 = 0x80;
    let service = known.service.to_lowercase();
    if known.id.to_uppercase().contains("&MI_") || service.starts_with("usbhub") {
        return None;
    }
    let is_drive = ["usbstor", "uaspstor"].contains(&service.as_str());
    let must_be_ejected = known.capabilities & (REMOVABLE | MAY_BE_PULLED_OUT) == REMOVABLE;
    let name = [known.reported_name, known.name]
        .into_iter()
        .map(|name| name.trim().to_string())
        .find(|name| !name.is_empty())?;
    Some(Device { name, ejects: (is_drive || must_be_ejected).then_some(number) })
}

/// Windows itself says whether it is safe to unplug now, or that something still uses the device.
pub fn eject(number: u32) {
    thread::spawn(move || unsafe { CM_Request_Device_EjectW(number, None, None, 0) });
}

fn text(bytes: &[u8]) -> String {
    let letters: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect();
    String::from_utf16_lossy(&letters)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_devices_but_not_their_parts() {
        let shown = |id: &str, service: &str, reported: &str, capabilities| {
            shown_as(
                Known {
                    id: id.into(),
                    service: service.into(),
                    reported_name: reported.into(),
                    name: "USB device".into(),
                    capabilities,
                },
                7,
            )
        };
        let device = |name: &str, ejects| Some(Device { name: name.into(), ejects });
        assert_eq!(shown(r"USB\VID_1&PID_2\1", "USBSTOR", "Ultra ", 0x94), device("Ultra", Some(7)));
        assert_eq!(shown(r"USB\VID_1&PID_2\1", "HidUsb", "", 0x84), device("USB device", None));
        assert_eq!(shown(r"USB\VID_1&PID_2\1", "other", "Disc", 0x04), device("Disc", Some(7)));
        assert_eq!(shown(r"USB\VID_1&PID_2&MI_00\1", "HidUsb", "Mouse", 0x84), None);
        assert_eq!(shown(r"USB\ROOT_HUB30\1", "USBHUB3", "", 0), None);
    }

    #[test]
    #[ignore = "asks this PC"]
    fn finds_the_devices_of_this_pc() {
        let found = connected();
        println!("{} devices, {} to eject", found.len(), found.iter().filter(|device| device.ejects.is_some()).count());
        assert!(found.iter().all(|device| !device.name.is_empty()));
    }
}

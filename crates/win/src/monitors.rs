//! Monitor enumeration with stable identities (DisplayConfig API).

use std::collections::HashMap;

use csm_core::geometry::{Monitor, Rect};
use windows::core::BOOL;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

const MONITORINFOF_PRIMARY: u32 = 1;

fn wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// GDI device name (`\\.\DISPLAY1`) → (monitor device path, friendly name).
fn display_config_names() -> HashMap<String, (String, String)> {
    let mut out = HashMap::new();
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            paths.as_mut_ptr(),
            &mut nm,
            modes.as_mut_ptr(),
            None,
        )
        .is_err()
        {
            return out;
        }
        for path in &paths[..np as usize] {
            let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            src.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            src.header.adapterId = path.sourceInfo.adapterId;
            src.header.id = path.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut src.header) != 0 {
                continue;
            }
            let mut tgt = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            tgt.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            tgt.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            tgt.header.adapterId = path.targetInfo.adapterId;
            tgt.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut tgt.header) != 0 {
                continue;
            }
            out.insert(
                wide(&src.viewGdiDeviceName),
                (
                    wide(&tgt.monitorDevicePath),
                    wide(&tgt.monitorFriendlyDeviceName),
                ),
            );
        }
    }
    out
}

unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
    let v = &mut *(lparam.0 as *mut Vec<HMONITOR>);
    v.push(h);
    BOOL(1)
}

/// Monitor information for an `HMONITOR`, with ids from `names`.
fn monitor_info(h: HMONITOR, names: &HashMap<String, (String, String)>) -> Option<Monitor> {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(h, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
            return None;
        }
        let gdi = wide(&info.szDevice);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
        let (id, name) = names
            .get(&gdi)
            .cloned()
            .filter(|(id, _)| !id.is_empty())
            .unwrap_or_else(|| (gdi.clone(), gdi.clone()));
        Some(Monitor {
            id,
            name: if name.is_empty() { gdi.clone() } else { name },
            gdi_name: gdi,
            rect: rect(info.monitorInfo.rcMonitor),
            work: rect(info.monitorInfo.rcWork),
            dpi: dx,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }
}

/// Connected monitors, primary first, then left-to-right.
///
/// Coordinates are physical pixels only if the calling thread is
/// Per-Monitor-V2 DPI aware (see [`crate::dpi`]).
pub fn monitors() -> Vec<Monitor> {
    let names = display_config_names();
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut handles as *mut _ as isize),
        );
    }
    let mut out: Vec<Monitor> = handles
        .into_iter()
        .filter_map(|h| monitor_info(h, &names))
        .collect();
    out.sort_by_key(|m| (!m.primary, m.rect.left, m.rect.top));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_least_one_primary_monitor() {
        crate::dpi::ensure_per_monitor_v2();
        let m = monitors();
        assert!(!m.is_empty());
        assert!(m[0].primary);
        assert_eq!(m.iter().filter(|m| m.primary).count(), 1);
        for mon in &m {
            assert!(mon.rect.contains_rect(&mon.work));
            assert!(mon.dpi >= 96);
            assert!(!mon.id.is_empty());
        }
    }

    #[test]
    #[ignore = "prints the local monitor setup; run manually"]
    fn print_monitors() {
        crate::dpi::ensure_per_monitor_v2();
        for m in monitors() {
            println!("{m:#?}");
        }
    }
}

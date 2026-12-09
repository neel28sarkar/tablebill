//! Getting bytes to a printer.
//!
//! * **Network** printers: raw TCP to port 9100 (the ESC/POS standard).
//! * **System** printers (USB, Bluetooth or shared, installed in the OS):
//!   raw job through the Windows print spooler, or CUPS (`lp -o raw`) on
//!   macOS and Linux. No vendor app is needed.
//! * **Serial**: Bluetooth printers paired with the computer (they appear as
//!   a serial port: COM5 on Windows, /dev/cu.<name> on Mac, /dev/rfcomm0 on
//!   Linux) and USB printers that appear as a serial/COM port.
//! * **Dialog**: handled by the UI (browser / OS print dialog), not here.

use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::settings::{PrinterKind, PrinterTarget};
use crate::{Error, Result};

/// Printers installed in the operating system.
pub fn list_system_printers() -> Vec<String> {
    #[cfg(windows)]
    {
        win::list()
    }
    #[cfg(not(windows))]
    {
        unix::list()
    }
}

/// Send raw printer bytes. Returns an error the cashier can understand.
pub fn send(target: &PrinterTarget, bytes: &[u8], job_name: &str) -> Result<()> {
    match target.kind {
        PrinterKind::Network => send_network(&target.name, bytes),
        PrinterKind::System => {
            if target.name.trim().is_empty() {
                return Err(Error::Printer(
                    "No printer chosen. Pick one in Settings → Printing".into(),
                ));
            }
            #[cfg(windows)]
            {
                win::send_raw(&target.name, bytes, job_name)
            }
            #[cfg(not(windows))]
            {
                unix::send_raw(&target.name, bytes, job_name)
            }
        }
        PrinterKind::Serial => send_serial(&target.name, target.baud, bytes),
        PrinterKind::Dialog => Err(Error::Printer("This printer uses the print dialog".into())),
    }
}

/// A Bluetooth or USB-serial port a printer may be on.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SerialPrinter {
    /// What to save in the settings ("COM5", "/dev/cu.MPT-II").
    pub port: String,
    /// Friendly label for the list ("MPT-II (Bluetooth)").
    pub label: String,
    /// "bluetooth" | "usb" | "other"
    pub kind: &'static str,
}

/// Bluetooth (paired) and USB-serial ports on this computer.
pub fn list_serial_ports() -> Vec<SerialPrinter> {
    let mut out: Vec<SerialPrinter> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let name = p.port_name;
            let short = name.rsplit('/').next().unwrap_or(&name).to_string();
            // Mac lists each port twice (tty.* and cu.*); cu.* is the one to send to.
            if cfg!(target_os = "macos") && !short.starts_with("cu.") {
                return None;
            }
            let low = short.to_ascii_lowercase();
            if low.contains("debug-console")
                || low.contains("bluetooth-incoming")
                || low.contains("wlan-debug")
            {
                return None;
            }
            let (kind, detail) = match &p.port_type {
                serialport::SerialPortType::BluetoothPort => ("bluetooth", "Bluetooth".to_string()),
                serialport::SerialPortType::UsbPort(u) => (
                    "usb",
                    match (&u.manufacturer, &u.product) {
                        (_, Some(prod)) => format!("USB · {prod}"),
                        (Some(m), None) => format!("USB · {m}"),
                        _ => "USB".to_string(),
                    },
                ),
                _ if low.starts_with("rfcomm") => ("bluetooth", "Bluetooth".to_string()),
                // Old built-in serial ports (ttyS0…) are never a receipt printer.
                _ if low.starts_with("ttys") && !cfg!(target_os = "macos") => return None,
                // Mac: a paired Bluetooth printer shows up as cu.<name> with no type.
                _ if cfg!(target_os = "macos") => ("bluetooth", "Bluetooth or USB".to_string()),
                _ => ("other", "Serial port".to_string()),
            };
            let shown = short.trim_start_matches("cu.").to_string();
            Some(SerialPrinter {
                label: format!("{shown} ({detail})"),
                port: name,
                kind,
            })
        })
        .collect();
    out.sort_by(|a, b| a.kind.cmp(b.kind).then(a.label.cmp(&b.label)));
    out.dedup_by(|a, b| a.port == b.port);
    out
}

fn send_serial(port: &str, baud: u32, bytes: &[u8]) -> Result<()> {
    let port = port.trim();
    if port.is_empty() {
        return Err(Error::Printer(
            "No Bluetooth/USB printer chosen. Pair it with this computer, then pick it in Settings → Printing".into(),
        ));
    }
    let baud = if baud == 0 { 9600 } else { baud };
    let mut p = serialport::new(port, baud)
        .timeout(Duration::from_secs(10))
        .open()
        .map_err(|e| {
            Error::Printer(format!(
                "Could not open the printer on {port} ({e}). Is it switched on, paired with this computer, and not printing for another app?"
            ))
        })?;
    // Bluetooth printers have small buffers: send in pieces so long bills don't get cut.
    for chunk in bytes.chunks(512) {
        p.write_all(chunk)
            .map_err(|e| Error::Printer(format!("Printing stopped: {e}")))?;
        std::thread::sleep(Duration::from_millis(20));
    }
    p.flush()?;
    Ok(())
}

fn send_network(addr: &str, bytes: &[u8]) -> Result<()> {
    let addr = addr.trim();
    if addr.is_empty() {
        return Err(Error::Printer(
            "No printer address. Enter it in Settings → Printing, e.g. 192.168.1.50".into(),
        ));
    }
    let with_port = if addr.contains(':') {
        addr.to_string()
    } else {
        format!("{addr}:9100")
    };
    let sock = with_port
        .to_socket_addrs()
        .map_err(|_| Error::Printer(format!("Printer address '{addr}' is not valid")))?
        .next()
        .ok_or_else(|| Error::Printer(format!("Printer address '{addr}' is not valid")))?;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_secs(4)).map_err(|_| {
        Error::Printer(format!("Could not reach the printer at {with_port}. Is it switched on and on the same network?"))
    })?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    stream
        .write_all(bytes)
        .map_err(|e| Error::Printer(format!("Printing stopped: {e}")))?;
    stream.flush()?;
    Ok(())
}

#[cfg(not(windows))]
mod unix {
    use super::*;
    use std::process::{Command, Stdio};

    pub fn list() -> Vec<String> {
        let out = Command::new("lpstat").arg("-e").output();
        if let Ok(o) = out {
            if o.status.success() {
                let names: Vec<String> = String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                if !names.is_empty() {
                    return names;
                }
            }
        }
        // Older CUPS: "printer NAME is idle..."
        Command::new("lpstat")
            .arg("-p")
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter_map(|l| {
                        l.strip_prefix("printer ")
                            .and_then(|r| r.split_whitespace().next())
                    })
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn send_raw(printer: &str, bytes: &[u8], job_name: &str) -> Result<()> {
        if printer.starts_with('-') {
            return Err(Error::Printer("Invalid printer name".into()));
        }
        let mut child = Command::new("lp")
            .args(["-d", printer, "-o", "raw", "-t", job_name])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| {
                Error::Printer("The printing system (CUPS) was not found on this computer".into())
            })?;
        child.stdin.take().expect("stdin").write_all(bytes)?;
        let out = child.wait_with_output()?;
        if !out.status.success() {
            return Err(Error::Printer(format!(
                "The printer '{printer}' refused the job: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Graphics::Printing::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    pub fn list() -> Vec<String> {
        unsafe {
            let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
            let (mut needed, mut count) = (0u32, 0u32);
            EnumPrintersW(flags, null(), 4, null_mut(), 0, &mut needed, &mut count);
            if needed == 0 {
                return Vec::new();
            }
            // u64 buffer keeps the structs properly aligned.
            let mut buf = vec![0u64; (needed as usize + 7) / 8];
            if EnumPrintersW(
                flags,
                null(),
                4,
                buf.as_mut_ptr() as *mut u8,
                needed,
                &mut needed,
                &mut count,
            ) == 0
            {
                return Vec::new();
            }
            let infos =
                std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, count as usize);
            infos.iter().map(|i| from_wide(i.pPrinterName)).collect()
        }
    }

    pub fn send_raw(printer: &str, bytes: &[u8], job_name: &str) -> Result<()> {
        let name = wide(printer);
        let mut doc_name = wide(job_name);
        let mut datatype = wide("RAW");
        unsafe {
            let mut h: HANDLE = null_mut();
            if OpenPrinterW(name.as_ptr(), &mut h, null()) == 0 {
                return Err(Error::Printer(format!(
                    "Could not open the printer '{printer}'"
                )));
            }
            let info = DOC_INFO_1W {
                pDocName: doc_name.as_mut_ptr(),
                pOutputFile: null_mut(),
                pDatatype: datatype.as_mut_ptr(),
            };
            let result = (|| {
                if StartDocPrinterW(h, 1, &info) == 0 {
                    return Err(Error::Printer(format!(
                        "The printer '{printer}' did not accept the job"
                    )));
                }
                StartPagePrinter(h);
                let mut written = 0u32;
                let ok = WritePrinter(
                    h,
                    bytes.as_ptr() as *const _,
                    bytes.len() as u32,
                    &mut written,
                );
                EndPagePrinter(h);
                EndDocPrinter(h);
                if ok == 0 || written as usize != bytes.len() {
                    return Err(Error::Printer(format!(
                        "Printing to '{printer}' did not finish"
                    )));
                }
                Ok(())
            })();
            ClosePrinter(h);
            result
        }
    }
}

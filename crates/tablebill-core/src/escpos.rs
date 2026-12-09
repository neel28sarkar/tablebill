//! ESC/POS output for thermal receipt printers (Epson, TVS, Rugtek, Xprinter,
//! Everycom, Posiflex, Retsol and most other 58 mm / 80 mm printers).
//!
//! The QR code is sent as a raster image rather than with the printer's own
//! QR command, because many low-cost printers do not support that command.

use crate::receipt::{self, Align, Block, Receipt, Rendered};
use crate::settings::Printing;
use crate::upi;

const ESC: u8 = 0x1B;
const GS: u8 = 0x1D;

/// Thermal printers in text mode only know plain ASCII.
pub fn to_printer_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '₹' => out.push_str("Rs"),
            '–' | '—' => out.push('-'),
            '‘' | '’' => out.push('\''),
            '“' | '”' => out.push('"'),
            '…' => out.push_str("..."),
            'à' | 'á' | 'â' | 'ä' | 'ã' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ñ' => out.push('n'),
            'ç' => out.push('c'),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c if c.is_whitespace() => out.push(' '),
            _ => out.push('?'),
        }
    }
    out
}

/// A copy of the receipt with every string made printer-safe, so that
/// column alignment is worked out on the text that is actually printed.
pub fn ascii_receipt(r: &Receipt) -> Receipt {
    let blocks = r
        .blocks
        .iter()
        .map(|b| match b {
            Block::Text {
                text,
                align,
                bold,
                big,
            } => Block::Text {
                text: to_printer_text(text),
                align: *align,
                bold: *bold,
                big: *big,
            },
            Block::Row {
                left,
                right,
                bold,
                tall,
            } => Block::Row {
                left: to_printer_text(left),
                right: to_printer_text(right),
                bold: *bold,
                tall: *tall,
            },
            Block::Pre { text, bold } => Block::Pre {
                text: to_printer_text(text),
                bold: *bold,
            },
            Block::Small { text } => Block::Small {
                text: to_printer_text(text),
            },
            other => other.clone(),
        })
        .collect();
    Receipt {
        columns: r.columns,
        paper_width_mm: r.paper_width_mm,
        blocks,
    }
}

/// Monochrome raster (GS v 0) of a QR code, centred on the paper.
fn qr_raster(data: &str, dots: usize) -> Option<Vec<u8>> {
    let m = upi::qr_matrix(data).ok()?;
    // About 2.5 cm wide (8 dots a mm), but never under 4 dots (0.5 mm) a
    // module, so cheap printers still print it sharp enough to scan.
    // n includes a 2-module quiet zone each side.
    let n = m.len() + 4;
    let target = (receipt::QR_MM * 8.0) as usize;
    let scale = (target / n).clamp(4, 8);
    let size = n * scale;
    if size > dots {
        return None;
    }
    let width_bytes = dots / 8;
    let left = (dots - size) / 2;
    let mut out = Vec::with_capacity(8 + width_bytes * size);
    out.extend_from_slice(&[GS, b'v', b'0', 0]);
    out.extend_from_slice(&[(width_bytes & 0xFF) as u8, (width_bytes >> 8) as u8]);
    out.extend_from_slice(&[(size & 0xFF) as u8, (size >> 8) as u8]);
    for y in 0..size {
        let my = y / scale;
        let mut row = vec![0u8; width_bytes];
        for x in 0..size {
            let mx = x / scale;
            let dark =
                my >= 2 && mx >= 2 && my - 2 < m.len() && mx - 2 < m.len() && m[my - 2][mx - 2];
            if dark {
                let px = left + x;
                row[px / 8] |= 0x80 >> (px % 8);
            }
        }
        out.extend_from_slice(&row);
    }
    Some(out)
}

/// Turn a receipt into printer bytes.
pub fn encode(r: &Receipt, p: &Printing) -> Vec<u8> {
    let r = ascii_receipt(r);
    let mut out: Vec<u8> = vec![ESC, b'@']; // reset
    out.extend_from_slice(&[ESC, b't', 0]); // code page PC437
    for item in receipt::render_lines(&r) {
        match item {
            Rendered::Line {
                text,
                bold,
                big,
                tall,
                align,
            } => {
                let a = match align {
                    Align::Left => 0,
                    Align::Center => 1,
                    Align::Right => 2,
                };
                out.extend_from_slice(&[ESC, b'a', a]);
                out.extend_from_slice(&[ESC, b'E', bold as u8]);
                let size = if big {
                    0x11
                } else if tall {
                    0x01
                } else {
                    0x00
                };
                out.extend_from_slice(&[GS, b'!', size]);
                out.extend_from_slice(text.as_bytes());
                out.push(b'\n');
            }
            Rendered::Qr(data) => {
                out.extend_from_slice(&[ESC, b'a', 0, ESC, b'E', 0, GS, b'!', 0]);
                if let Some(img) = qr_raster(&data, p.dots()) {
                    out.extend_from_slice(&img);
                    out.push(b'\n');
                }
            }
            Rendered::Blank => out.push(b'\n'),
            Rendered::Small(text) => {
                // ESC M 1 = font B (smaller), then back to font A.
                out.extend_from_slice(&[ESC, b'a', 1, ESC, b'E', 0, GS, b'!', 0, ESC, b'M', 1]);
                out.extend_from_slice(text.as_bytes());
                out.push(b'\n');
                out.extend_from_slice(&[ESC, b'M', 0]);
            }
        }
    }
    out.extend_from_slice(&[ESC, b'a', 0, ESC, b'E', 0, GS, b'!', 0]);
    out.extend_from_slice(&[ESC, b'd', p.feed_lines.min(10) as u8]);
    if p.cut_paper {
        out.extend_from_slice(&[GS, b'V', 66, 0]); // feed and partial cut
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ascii() {
        assert_eq!(to_printer_text("₹ 120 – Café"), "Rs 120 - Cafe");
        assert_eq!(to_printer_text("पनीर"), "????");
    }
    #[test]
    fn qr_fits() {
        let img = qr_raster("upi://pay?pa=a@b&am=1.00", 384).unwrap();
        assert_eq!(img[4] as usize + ((img[5] as usize) << 8), 48);
    }
}

//! A tiny, dependency-free PDF writer for receipts.
//!
//! The PDF is the same width as the thermal paper and as tall as the bill,
//! uses the built-in Courier font (so it looks exactly like the printout and
//! stays a few kilobytes), and draws the UPI QR as vector squares.

use crate::escpos::ascii_receipt;
use crate::receipt::{self, Align, Receipt, Rendered};
use crate::upi;

const MM: f64 = 72.0 / 25.4;

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if c.is_ascii() && !c.is_ascii_control() => o.push(c),
            _ => o.push('?'),
        }
    }
    o
}

pub fn render(r: &Receipt, title: &str) -> Vec<u8> {
    let r = ascii_receipt(r);
    let page_w = r.paper_width_mm as f64 * MM;
    let printable_mm = if r.paper_width_mm <= 60 {
        r.paper_width_mm - 10
    } else {
        r.paper_width_mm - 8
    } as f64;
    let printable = printable_mm * MM;
    let margin_x = (page_w - printable) / 2.0;
    let cols = r.columns as f64;
    let size = printable / (cols * 0.6); // Courier is 0.6 em wide
    let char_w = size * 0.6;
    let line_h = size * 1.3;
    let margin_y = 6.0 * MM;

    let lines = receipt::render_lines(&r);

    // First pass: height.
    let qr_size = (crate::receipt::QR_MM * MM).min(printable);
    let mut height = 0.0;
    for l in &lines {
        height += match l {
            Rendered::Line { big, tall, .. } => {
                if *big {
                    line_h * 2.0
                } else if *tall {
                    line_h * 1.5
                } else {
                    line_h
                }
            }
            Rendered::Qr(_) => qr_size + line_h,
            Rendered::Blank => line_h * 0.6,
            Rendered::Small(_) => crate::receipt::SMALL_PT * 1.35,
        };
    }
    let page_h = (height + margin_y * 2.0).max(60.0 * MM);

    // Second pass: drawing commands.
    let mut c = String::new();
    let mut y = page_h - margin_y;
    for l in &lines {
        match l {
            Rendered::Line {
                text,
                bold,
                big,
                tall,
                align,
            } => {
                let scale = if *big { 2.0 } else { 1.0 };
                let h = if *big {
                    line_h * 2.0
                } else if *tall {
                    line_h * 1.5
                } else {
                    line_h
                };
                y -= h;
                let w = text.chars().count() as f64 * char_w * scale;
                let x = match align {
                    Align::Left => margin_x,
                    Align::Center => margin_x + ((printable - w) / 2.0).max(0.0),
                    Align::Right => margin_x + (printable - w).max(0.0),
                };
                let font = if *bold { "F2" } else { "F1" };
                let fs = size * scale;
                c.push_str(&format!(
                    "BT /{font} {fs:.2} Tf {x:.2} {:.2} Td ({}) Tj ET\n",
                    y + h * 0.22,
                    esc(text)
                ));
            }
            Rendered::Qr(data) => {
                y -= qr_size + line_h * 0.5;
                if let Ok(m) = upi::qr_matrix(data) {
                    let n = m.len() as f64;
                    let cell = qr_size / n;
                    let x0 = margin_x + (printable - qr_size) / 2.0;
                    for (row, cells) in m.iter().enumerate() {
                        for (col, dark) in cells.iter().enumerate() {
                            if *dark {
                                let x = x0 + col as f64 * cell;
                                let yy = y + qr_size - (row as f64 + 1.0) * cell;
                                c.push_str(&format!(
                                    "{x:.2} {yy:.2} {:.2} {:.2} re\n",
                                    cell + 0.05,
                                    cell + 0.05
                                ));
                            }
                        }
                    }
                    c.push_str("0 g f\n");
                }
                y -= line_h * 0.5;
            }
            Rendered::Blank => y -= line_h * 0.6,
            Rendered::Small(text) => {
                let h = crate::receipt::SMALL_PT * 1.35;
                y -= h;
                let fs = crate::receipt::SMALL_PT;
                let w = text.chars().count() as f64 * fs * 0.6;
                let x = margin_x + ((printable - w) / 2.0).max(0.0);
                c.push_str(&format!(
                    "BT /F1 {fs:.2} Tf {x:.2} {:.2} Td ({}) Tj ET\n",
                    y + h * 0.22,
                    esc(text)
                ));
            }
        }
    }

    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>"
        ),
        format!("<< /Length {} >>\nstream\n{}endstream", c.len(), c),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>".to_string(),
        format!(
            "<< /Title ({}) /Producer (TableBill {}) /CreationDate (D:{}) >>",
            esc(title),
            crate::VERSION,
            chrono::Local::now().format("%Y%m%d%H%M%S")
        ),
    ];
    let mut pdf: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            xref
        )
        .as_bytes(),
    );
    pdf
}

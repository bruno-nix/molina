//! pdf.rs - a tiny PDF writer for plain-text reports.
//!
//! A PDF is a list of numbered "objects" plus a table (xref) that says
//! where each object starts. We write the simplest possible PDF: pages of
//! text lines in the built-in Helvetica font. No extra library needed.

/// How many text lines fit on one page.
const LINES_PER_PAGE: usize = 50;

/// Escapes characters that have a special meaning inside PDF text.
fn escape(line: &str) -> String {
    let mut out = String::new();
    for c in line.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'), // Helvetica basic set: replace anything else
        }
    }
    out
}

/// Builds the bytes of a PDF file from lines of text.
pub fn simple_pdf(lines: &[String]) -> Vec<u8> {
    let empty: Vec<String> = vec![String::new()];
    let source = if lines.is_empty() { &empty } else { lines };
    let pages: Vec<&[String]> = source.chunks(LINES_PER_PAGE).collect();

    // Object numbers: 1 = catalog, 2 = page list, 3 = font,
    // then for each page: a page object and a content object.
    let mut objects: Vec<String> = Vec::new();
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()));
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());

    for (i, page) in pages.iter().enumerate() {
        let content_id = 5 + 2 * i;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));

        // BT..ET = begin/end text. Td = move to top-left. TL = line height. T* = next line.
        let mut stream = String::from("BT /F1 11 Tf 50 800 Td 15 TL\n");
        for line in page.iter() {
            stream.push_str(&format!("({}) Tj T*\n", escape(line)));
        }
        stream.push_str("ET");
        objects.push(format!("<< /Length {} >>\nstream\n{}\nendstream", stream.len(), stream));
    }

    // Write header, objects and remember where each object starts.
    let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut offsets: Vec<usize> = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{}\nendobj\n", i + 1, body).as_bytes());
    }

    // The cross-reference table lets readers jump straight to any object.
    let xref_start = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for off in &offsets {
        out.extend(format!("{:010} 00000 n \n", off).as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            xref_start
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_valid_looking_pdf() {
        let pdf = simple_pdf(&["Hello (world)".to_string()]);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.trim_end().ends_with("%%EOF"));
        assert!(text.contains("Hello \\(world\\)"));
    }

    #[test]
    fn splits_long_reports_into_pages() {
        let lines: Vec<String> = (0..120).map(|i| format!("line {i}")).collect();
        let text = String::from_utf8_lossy(&simple_pdf(&lines)).to_string();
        assert!(text.contains("/Count 3"));
    }
}

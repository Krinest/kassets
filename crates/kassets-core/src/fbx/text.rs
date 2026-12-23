//! What an old exporter writes wrong in a text FBX, and that the library refuses.

/// The exporter of Blender 2.61, and of the versions around it, writes the vertices of a mesh a
/// second time after its layers, without saying what they are: `},1.0,2.0,…`. They are already in
/// the mesh: this gives the same text with spaces in their place, or None when it is not such a
/// file.
pub(super) fn without_stray_numbers(text: &[u8]) -> Option<Vec<u8>> {
    const EXPORTER: &[u8] = b"Blender FBX Exporter";
    let start = &text[..text.len().min(1_024)];
    if !start.windows(EXPORTER.len()).any(|word| word == EXPORTER) {
        return None;
    }
    let mut clean = text.to_vec();
    let mut found = false;
    let (mut in_string, mut in_comment, mut after_block) = (false, false, false);
    for byte in &mut clean {
        match *byte {
            b'\n' => in_comment = false,
            _ if in_comment => {}
            b'"' => {
                in_string = !in_string;
                after_block = false;
            }
            _ if in_string => {}
            b';' => in_comment = true,
            b'}' => after_block = true,
            b'0'..=b'9' | b',' | b'.' | b'-' | b'+' if after_block => {
                *byte = b' ';
                found = true;
            }
            b' ' | b'\t' | b'\r' => {}
            _ => after_block = false,
        }
    }
    found.then_some(clean)
}

#[cfg(test)]
mod tests {
    use super::without_stray_numbers;

    #[test]
    fn only_the_numbers_after_a_block_are_taken_out() {
        let read = |text: &str| {
            let text = format!("; Created by Blender FBX Exporter\n{text}");
            let clean = without_stray_numbers(text.as_bytes());
            clean.map(|clean| String::from_utf8(clean).unwrap())
        };
        let start = "; Created by Blender FBX Exporter\n";
        let kept = "A: 1,2 {\n\tB: \"},3\"\n} ; },4\nC: 5\n";
        assert_eq!(read(kept), None);
        let clean = read("A: {\n},1.5,-2\n\t,3\nB: 4\n").unwrap();
        assert_eq!(clean, format!("{start}A: {{\n}}       \n\t  \nB: 4\n"));
        assert_eq!(without_stray_numbers(b"A: {\n},1.5\n"), None);
    }
}

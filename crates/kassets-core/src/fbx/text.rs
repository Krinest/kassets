//! What the library does not see in a text FBX, or refuses.

/// Whether the text ends inside a block. The library takes the end of the file for the one of
/// `Objects`: half of the parts would be missing without a word.
pub(super) fn is_cut(text: &[u8]) -> bool {
    let depth = outside_strings(text).fold(0_usize, |depth, (_, byte)| match byte {
        b'{' => depth + 1,
        b'}' => depth.saturating_sub(1),
        _ => depth,
    });
    depth > 0
}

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
    let (mut found, mut after_block) = (false, false);
    for (at, byte) in outside_strings(text) {
        match byte {
            b'}' => after_block = true,
            b'0'..=b'9' | b',' | b'.' | b'-' | b'+' if after_block => {
                clean[at] = b' ';
                found = true;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ => after_block = false,
        }
    }
    found.then_some(clean)
}

/// What is neither in a comment nor between quotes. The quotes are given.
fn outside_strings(text: &[u8]) -> impl Iterator<Item = (usize, u8)> {
    let (mut in_string, mut in_comment) = (false, false);
    let bytes = text.iter().copied().enumerate();
    bytes.filter(move |&(_, byte)| match byte {
        _ if in_comment => {
            in_comment = byte != b'\n';
            false
        }
        b'"' => {
            in_string = !in_string;
            true
        }
        b';' if !in_string => {
            in_comment = true;
            false
        }
        _ => !in_string,
    })
}

#[cfg(test)]
mod tests {
    use super::{is_cut, without_stray_numbers};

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

    #[test]
    fn a_text_that_ends_in_a_block_is_cut() {
        assert!(is_cut(b"Objects: {\n\tA: \"}\" {\n\t} ; }\n"));
        assert!(!is_cut(b"Objects: {\n\tA: \"{\" {\n\t} ; {\n}\n"));
    }
}

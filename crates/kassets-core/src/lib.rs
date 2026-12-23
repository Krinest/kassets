//! Reading, model, variants and checks: no GPU, no window.

use std::path::Path;

/// Whether a file is a model Kassets opens, judged on its name alone.
pub fn is_model(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("fbx") || ext.eq_ignore_ascii_case("glb"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_an_fbx_or_a_glb_whatever_the_case() {
        assert!(is_model(Path::new("chairs/chair.fbx")));
        assert!(is_model(Path::new("chairs/CHAIR.GLB")));
    }

    #[test]
    fn another_file_is_not_a_model() {
        assert!(!is_model(Path::new("chairs/chair.png")));
        assert!(!is_model(Path::new("chairs/fbx")));
    }

    #[test]
    fn opens() {}

    #[test]
    fn opens_twice() {}
}

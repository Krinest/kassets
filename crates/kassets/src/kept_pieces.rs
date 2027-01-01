//! The pieces that commands made, kept in the cache folder of the user so that the next one takes them
//! without breaking the parts again: see `docs/pieces.md`.

use std::sync::{Arc, OnceLock};

use kassets_core::engine::breaks::KeptPieces;
use kassets_core::user_cache::Store;

use crate::kept_motions;

/// Those of the cache of the user, one for all the models of a command, which count its bytes once. None
/// without a home, or a program whose file can be told from another.
pub fn kept() -> Option<Arc<KeptPieces>> {
    static KEPT: OnceLock<Option<Arc<KeptPieces>>> = OnceLock::new();
    let kept = KEPT.get_or_init(|| {
        let variable = |name: &str| std::env::var_os(name);
        let (cache, home) = (variable("XDG_CACHE_HOME"), variable("HOME"));
        let folder = Store::folder(cache.as_deref(), home.as_deref(), KeptPieces::KIND)?;
        Some(Arc::new(KeptPieces::new(folder, kept_motions::program()?)))
    });
    kept.clone()
}

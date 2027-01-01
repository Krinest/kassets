//! Why a hand cannot place something that is in a model: one sentence for each reason, for whoever reads
//! the places and for whoever writes them.

/// What a part is, when it is not a piece that the model places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed<'a> {
    /// The model.
    Itself,
    /// This script draws it.
    Drawn(&'a str),
    /// It is in this file, that the model places.
    InFile(&'a str),
    /// It is in the model of this script, that the model places.
    InScript(&'a str),
    /// It is in `holder`, a model that stays in the script that places it.
    Stays { holder: &'a str, script: &'a str },
}

impl Fixed<'_> {
    /// The sentence. `piece` is the last step of the path of the part.
    pub fn said(self, piece: &str) -> String {
        match self {
            Self::Itself => {
                format!("{piece} is the model itself: what places it says where it is")
            }
            Self::Drawn(script) => format!("{piece} is drawn by {script}, not placed"),
            Self::InFile(file) => {
                format!("{piece} is in {file}: a file says itself where its parts are")
            }
            Self::InScript(script) => format!("{piece} is in {script}: open it to move it there"),
            Self::Stays { holder, script } => {
                // Without its rank among those of one name.
                let own = holder.split('#').next().unwrap_or(holder);
                let places = format!("./{own}.placed.toml");
                format!(
                    "{piece} is in {holder}, a model that stays in {script}, so you write its place \
                     yourself: put placed = {places:?} in the ka.model of {holder}, and a table for {piece} in that file, \
                     beside {script}"
                )
            }
        }
    }
}

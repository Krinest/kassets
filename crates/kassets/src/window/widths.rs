//! How wide the library is beside the view, which makes a list or a grid of it. Plain values, which
//! know nothing of a window.

/// The least the library is, and the least it leaves to the view.
pub const LEAST: f32 = 240.0;
pub const LEAST_VIEW: f32 = 330.0;

/// The width of the column of the categories in a window of this one, its line with it.
pub fn column(window: f32) -> f32 {
    if window < 1400.0 { 168.0 } else { 200.0 }
}

/// From this width on, it is a grid.
const GRID: f32 = 400.0;
/// The width of the list until it is changed.
const LIST: f32 = 320.0;
/// The line between the two.
const LINE: f32 = 1.0;

/// The list and the grid have each their own width.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Both {
    list: f32,
    /// None until there was one.
    grid: Option<f32>,
    is_grid: bool,
}

pub struct Widths {
    now: Both,
    /// As it was when the line began to move.
    before: Option<Both>,
    /// Without pictures there is no grid.
    has_grid: bool,
}

impl Widths {
    pub fn new(has_grid: bool) -> Self {
        Self {
            now: Both {
                list: LIST,
                grid: None,
                is_grid: false,
            },
            before: None,
            has_grid,
        }
    }

    /// The width of the list, the one of the grid once there was one, and which of them is there.
    pub fn kept(&self) -> (f32, Option<f32>, bool) {
        (self.now.list, self.now.grid, self.now.is_grid)
    }

    /// As they were kept. A width that is not one of a list, or of a grid, changes nothing.
    pub fn restore(&mut self, list: Option<f32>, grid: Option<f32>, is_grid: bool) {
        self.now.list = list
            .filter(|width| (LEAST..GRID).contains(width))
            .unwrap_or(self.now.list);
        self.now.grid = grid.filter(|width| *width >= GRID).or(self.now.grid);
        self.now.is_grid = is_grid && self.has_grid && self.now.grid.is_some();
        self.before = None;
    }

    pub fn has_grid(&self) -> bool {
        self.has_grid
    }

    pub fn is_grid(&self) -> bool {
        self.now.is_grid
    }

    /// The most it may be in a window of this width.
    pub fn most(&self, window: f32) -> f32 {
        let most = window - LINE - LEAST_VIEW;
        let most = if self.has_grid {
            most
        } else {
            most.min(GRID - 1.0)
        };
        most.max(LEAST)
    }

    /// The width it was given, which a smaller window does not change.
    pub fn given(&self) -> f32 {
        match self.now.grid.filter(|_| self.now.is_grid) {
            Some(grid) => grid,
            None => self.now.list,
        }
    }

    /// The width it has in a window of this one.
    pub fn in_window(&self, window: f32) -> f32 {
        self.given().clamp(LEAST, self.most(window))
    }

    /// The one it has when nobody changed it.
    pub fn usual(&self, window: f32) -> f32 {
        if !self.now.is_grid {
            return LIST;
        }
        // The view keeps a third of the window, within what is of use to it.
        let view = (window * 0.32).clamp(LEAST_VIEW + 20.0, 820.0);
        (window - LINE - view).max(GRID)
    }

    /// From the list to the grid, or back.
    pub fn turn(&mut self, window: f32) {
        if !self.has_grid {
            return;
        }
        self.now.is_grid = !self.now.is_grid;
        if self.now.is_grid && self.now.grid.is_none() {
            self.now.grid = Some(self.usual(window));
        }
    }

    /// The line moves, and stops there once it `is_done`.
    pub fn resize(&mut self, width: f32, is_done: bool) {
        let before = *self.before.get_or_insert(self.now);
        // The one that is passed on the way keeps the width it had.
        self.now = before;
        self.now.is_grid = self.has_grid && width >= GRID;
        if self.now.is_grid {
            self.now.grid = Some(width);
        } else {
            self.now.list = width;
        }
        if is_done {
            self.before = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_and_the_grid_keep_each_their_width() {
        let mut widths = Widths::new(true);
        assert_eq!((widths.in_window(1280.0), widths.is_grid()), (320.0, false));
        widths.resize(350.0, true);
        widths.turn(1280.0);
        let usual = widths.in_window(1280.0);
        assert!(widths.is_grid() && usual >= GRID);
        assert!(1280.0 - usual > LEAST_VIEW);
        widths.resize(700.0, true);
        widths.turn(1280.0);
        assert_eq!((widths.given(), widths.is_grid()), (350.0, false));

        // Across the limit, by the hand: the list does not keep the last width on the way.
        for width in [380.0, 399.0, 400.0, 620.0] {
            widths.resize(width, false);
        }
        widths.resize(620.0, true);
        assert_eq!((widths.given(), widths.is_grid()), (620.0, true));
        widths.turn(1280.0);
        assert_eq!(widths.given(), 350.0);
    }

    #[test]
    fn the_widths_come_back_within_their_limits() {
        let mut widths = Widths::new(true);
        widths.resize(350.0, true);
        widths.resize(620.0, true);
        let (list, grid, is_grid) = widths.kept();
        let mut next = Widths::new(true);
        next.restore(Some(list), grid, is_grid);
        assert_eq!(next.kept(), widths.kept());
        // A width of the one is not a width of the other.
        next.restore(Some(500.0), Some(100.0), false);
        assert_eq!(next.kept(), (350.0, Some(620.0), false));

        let mut without = Widths::new(false);
        without.restore(Some(300.0), Some(620.0), true);
        assert_eq!((without.given(), without.is_grid()), (300.0, false));
        Widths::new(true).restore(None, None, true);
    }

    #[test]
    fn the_view_keeps_its_room() {
        let mut widths = Widths::new(true);
        widths.turn(1920.0);
        for window in [1920.0, 1100.0, 800.0, 700.0] {
            assert!(window - LINE - widths.in_window(window) >= LEAST_VIEW);
        }
        // Too small for both.
        assert_eq!(widths.in_window(400.0), LEAST);
        // It is there again with the room.
        assert_eq!(widths.in_window(1920.0), widths.given());
    }

    #[test]
    fn there_is_no_grid_without_pictures() {
        let mut widths = Widths::new(false);
        widths.turn(1280.0);
        widths.resize(900.0, true);
        assert!(!widths.is_grid());
        assert!(widths.in_window(1280.0) < GRID);
    }
}

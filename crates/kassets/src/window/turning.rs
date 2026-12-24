//! The camera and the mouse that holds it: plain values, which know nothing of a window.

use kassets_render::Camera;

/// The degrees the object turns by when the mouse moves by a pixel of the interface.
const DEGREES: f32 = 0.4;

/// A camera that goes around what it looks at while the mouse is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    pub camera: Camera,
    /// Where the mouse was last seen, while it holds the object.
    held: Option<[f32; 2]>,
}

impl Turning {
    pub fn new(camera: Camera) -> Self {
        Self { camera, held: None }
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn hold(&mut self, at: [f32; 2]) {
        self.held = Some(at);
    }

    pub fn release(&mut self) {
        self.held = None;
    }

    /// The mouse is now there. What it holds follows it: to the right, the camera goes to the left.
    pub fn follow(&mut self, to: [f32; 2]) {
        let Some(from) = &mut self.held else { return };
        let (across, down) = (to[0] - from[0], to[1] - from[1]);
        *from = to;
        let camera = &mut self.camera;
        camera.yaw = (camera.yaw - across * DEGREES).rem_euclid(360.0);
        // From the height of the object to right above it.
        camera.pitch = (camera.pitch + down * DEGREES).clamp(0.0, 90.0);
    }
}

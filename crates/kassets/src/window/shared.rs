//! The device that draws the window. The pictures are drawn with it too, in textures the window
//! shows without a copy.

use gpui_kit::{Bounds, DevicePixels, Pixels, Window, size};
use gpui_renderer_wgpu::{WgpuContext, WgpuDynamicTexture, wgpu_context};
use kassets_render::{Error, Shadows};

/// A device shared with a window. The tests have their own: one that belongs to GPUI only exists
/// with a real window.
pub trait Shared {
    fn device(&self) -> &wgpu::Device;
    fn queue(&self) -> &wgpu::Queue;
    /// The one of its textures.
    fn format(&self) -> wgpu::TextureFormat;
    fn is_lost(&self) -> bool;
    /// Who draws, when the window was refused Vulkan: the toolkit then takes OpenGL, which lacks what the
    /// light of a model needs.
    fn without_vulkan(&self) -> Option<String>;
    fn texture(&self, width: u32, height: u32) -> Result<Box<dyn Shown>, String>;

    /// How finely the light of a model is drawn: as on the command line, but in a test that says
    /// otherwise.
    fn shadows(&self) -> Shadows {
        Shadows::EXACT
    }
}

/// A texture that is drawn in, then shown in the window.
pub trait Shown {
    fn draw(&self, window: &mut Window, draw: Draw) -> Result<(), String>;
    fn paint(&self, window: &mut Window, bounds: Bounds<Pixels>) -> Result<(), String>;
}

pub type Draw<'a> = &'a mut dyn FnMut(&wgpu::TextureView) -> Result<(), Error>;

/// The device that draws the windows now. None before the first one, and while a lost device is
/// being replaced.
pub fn current() -> Option<Box<dyn Shared>> {
    wgpu_context().map(|context| Box::new(context) as Box<dyn Shared>)
}

impl Shared for WgpuContext {
    fn device(&self) -> &wgpu::Device {
        &self.device
    }

    fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    fn format(&self) -> wgpu::TextureFormat {
        self.color_texture_format()
    }

    fn is_lost(&self) -> bool {
        self.device_lost()
    }

    fn without_vulkan(&self) -> Option<String> {
        let who = self.adapter.get_info();
        (who.backend == wgpu::Backend::Gl).then_some(who.name)
    }

    fn texture(&self, width: u32, height: u32) -> Result<Box<dyn Shown>, String> {
        let size = size(DevicePixels(width as i32), DevicePixels(height as i32));
        match self.create_dynamic_texture(size) {
            Ok(texture) => Ok(Box::new(texture)),
            Err(error) => Err(format!("{error:#}")),
        }
    }
}

impl Shown for WgpuDynamicTexture {
    fn draw(&self, window: &mut Window, draw: Draw) -> Result<(), String> {
        self.render(window, |view| Ok(draw(view)?))
            .map_err(|error| format!("{error:#}"))
    }

    fn paint(&self, window: &mut Window, bounds: Bounds<Pixels>) -> Result<(), String> {
        WgpuDynamicTexture::paint(self, window, bounds).map_err(|error| format!("{error:#}"))
    }
}

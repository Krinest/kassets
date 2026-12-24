//! The device everything is drawn with.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use wgpu::DeviceType;

/// What draws: never guessed, because the same picture is not drawn to the bit by both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    /// A graphics card.
    Card,
    /// A driver that runs on the processor, as Mesa's lavapipe does.
    Software,
}

/// A device, its queue, and the adapter they come from.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::AdapterInfo,
}

impl Gpu {
    /// Opens a device without a window.
    pub fn open(driver: Driver) -> Result<Self, Error> {
        let backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapters = pollster::block_on(instance.enumerate_adapters(backends));
        let found: Vec<_> = adapters.iter().map(wgpu::Adapter::get_info).collect();
        let types: Vec<_> = found.iter().map(|info| info.device_type).collect();
        let Some(chosen) = choose(driver, &types) else {
            return Err(Error::NoAdapter {
                driver,
                found: found.into_iter().map(|info| info.name).collect(),
            });
        };
        let adapter = &adapters[chosen];
        // The limits the window's device has: what works here works with that one.
        let limits = wgpu::Limits::downlevel_defaults()
            .using_resolution(adapter.limits())
            .using_alignment(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kassets"),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|error| Error::Device(error.to_string()))?;
        Ok(Self {
            device,
            queue,
            adapter: adapter.get_info(),
        })
    }
}

fn choose(driver: Driver, types: &[DeviceType]) -> Option<usize> {
    let rank = |kind: DeviceType| match (driver, kind) {
        (Driver::Software, DeviceType::Cpu) => Some(0),
        (Driver::Software, _) | (Driver::Card, DeviceType::Cpu) => None,
        (Driver::Card, DeviceType::DiscreteGpu) => Some(0),
        (Driver::Card, DeviceType::IntegratedGpu) => Some(1),
        (Driver::Card, DeviceType::VirtualGpu) => Some(2),
        (Driver::Card, DeviceType::Other) => Some(3),
    };
    (0..types.len())
        .filter_map(|index| Some((rank(types[index])?, index)))
        .min()
        .map(|(_, index)| index)
}

/// Why nothing could be drawn.
#[derive(Debug)]
pub enum Error {
    NoAdapter {
        driver: Driver,
        found: Vec<String>,
    },
    Device(String),
    /// The device lacks something the pictures need.
    Unsupported(String),
    Size {
        width: u32,
        height: u32,
    },
    /// The device has no memory left for what was asked.
    Memory(String),
    Read(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter { driver, found } => {
                f.write_str(match driver {
                    Driver::Card => "no graphics card with a Vulkan driver",
                    Driver::Software => "no Vulkan driver that runs on the processor (lavapipe)",
                })?;
                if found.is_empty() {
                    f.write_str("; Vulkan finds no device at all")
                } else {
                    write!(f, "; Vulkan finds only: {}", found.join(", "))
                }
            }
            Self::Device(reason) => write!(f, "the graphics device does not open: {reason}"),
            Self::Unsupported(reason) => {
                write!(f, "this graphics device cannot draw a model: {reason}")
            }
            Self::Size { width, height } => {
                write!(f, "this device cannot draw a picture of {width} x {height}")
            }
            Self::Memory(reason) => write!(f, "the graphics device has no memory left: {reason}"),
            Self::Read(reason) => write!(f, "the picture cannot be read back: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

/// Makes things on the device, or says that its memory is full.
pub(crate) fn with_memory<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Result<T, Error> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let made = make();
    match pollster::block_on(scope.pop()) {
        Some(error) => Err(Error::Memory(error.to_string())),
        None => Ok(made),
    }
}

/// How often the device is asked whether it is done.
const LOOK: Duration = Duration::from_millis(1);
/// A device that is given a small piece of work and has not done it after this is lost.
const LOST: Duration = Duration::from_secs(60);

/// Waits until something is there, that comes from the device.
///
/// The device is asked again and again rather than waited for: while it waits, wgpu holds a lock
/// that showing the next image of a window needs, and the device may be the one of a window.
pub(crate) fn until<T>(
    device: &wgpu::Device,
    mut there: impl FnMut() -> Option<T>,
) -> Result<T, Error> {
    loop {
        device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| Error::Read(error.to_string()))?;
        if let Some(there) = there() {
            return Ok(there);
        }
        thread::sleep(LOOK);
    }
}

/// Waits until the device has done all it was given.
pub(crate) fn done(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), Error> {
    let done = Arc::new(AtomicBool::new(false));
    let told = done.clone();
    queue.on_submitted_work_done(move || told.store(true, Ordering::Release));
    let start = Instant::now();
    let answered = until(device, || {
        let done = done.load(Ordering::Acquire);
        (done || start.elapsed() > LOST).then_some(done)
    })?;
    if answered {
        Ok(())
    } else {
        Err(Error::Read("the device does not answer".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_driver_is_never_replaced_by_the_other_kind() {
        use DeviceType::{Cpu, DiscreteGpu, IntegratedGpu};
        let all = [Cpu, IntegratedGpu, DiscreteGpu];
        assert_eq!(choose(Driver::Software, &all), Some(0));
        assert_eq!(choose(Driver::Card, &all), Some(2));
        assert_eq!(choose(Driver::Software, &all[1..]), None);
        assert_eq!(choose(Driver::Card, &all[..1]), None);
    }

    #[test]
    fn a_missing_driver_says_what_was_found() {
        let message = |found| {
            let driver = Driver::Software;
            Error::NoAdapter { driver, found }.to_string()
        };
        assert!(message(vec![]).ends_with("(lavapipe); Vulkan finds no device at all"));
        assert!(message(vec!["Card A".into()]).ends_with("finds only: Card A"));
    }
}

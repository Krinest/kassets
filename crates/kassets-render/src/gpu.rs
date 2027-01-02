//! The device everything is drawn with.

use std::thread;
use std::time::Duration;
use std::{error, fmt, iter};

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
        Self::with(driver, wgpu::Features::empty())
    }

    /// The same, with the timestamps of the card when it has them: for what measures it.
    #[doc(hidden)]
    pub fn timed(driver: Driver) -> Result<Self, Error> {
        let wanted = wgpu::Features::TIMESTAMP_QUERY;
        Self::with(
            driver,
            wanted | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        )
    }

    /// What a renderer can do with, when the card has it: pieces drawn together are then asked for several
    /// draws at once (see `renderer::write_asks`).
    fn useful() -> wgpu::Features {
        wgpu::Features::INDIRECT_FIRST_INSTANCE
    }

    /// The same, with a card that lets a shader read so many bytes of a buffer at most.
    #[cfg(test)]
    pub(crate) fn with_binding(driver: Driver, bytes: u64) -> Result<Self, Error> {
        let narrow = |limits: &mut wgpu::Limits| limits.max_storage_buffer_binding_size = bytes;
        Self::narrowed(driver, Self::useful(), narrow)
    }

    /// The same as the device of the window, which asks for none of them.
    #[cfg(test)]
    pub(crate) fn as_a_window(driver: Driver) -> Result<Self, Error> {
        Self::narrowed(driver, wgpu::Features::empty(), |_| {})
    }

    /// Asks for those of the features that the adapter has.
    fn with(driver: Driver, wanted: wgpu::Features) -> Result<Self, Error> {
        Self::narrowed(driver, wanted | Self::useful(), |_| {})
    }

    fn narrowed(
        driver: Driver,
        wanted: wgpu::Features,
        narrow: impl FnOnce(&mut wgpu::Limits),
    ) -> Result<Self, Error> {
        let backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            // A debug build names what it makes on the card. For that, the Vulkan loader of Ubuntu 22.04
            // (1.3.204) goes through the devices of the whole process without a lock, and dies when
            // another thread opens or closes one.
            flags: wgpu::InstanceFlags::from_build_config() - wgpu::InstanceFlags::DEBUG,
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
        let mut limits = wgpu::Limits::downlevel_defaults()
            .using_resolution(adapter.limits())
            .using_alignment(adapter.limits());
        narrow(&mut limits);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kassets"),
            required_features: adapter.features() & wanted,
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
    Unsupported {
        /// On one line.
        what: String,
        /// All that is known of it, over many lines, for who looks for the cause.
        whole: String,
    },
    Size {
        width: u32,
        height: u32,
    },
    /// The device has no memory left for what was asked.
    Memory(String),
    /// The device was lost on the way.
    Lost(String),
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
            Self::Unsupported { what, .. } => {
                write!(f, "this graphics device cannot draw a model: {what}")
            }
            Self::Size { width, height } => {
                write!(f, "this device cannot draw a picture of {width} x {height}")
            }
            Self::Memory(reason) => write!(f, "the graphics device has no memory left: {reason}"),
            Self::Lost(reason) => write!(f, "the graphics device was lost: {reason}"),
            Self::Read(reason) => write!(f, "the picture cannot be read back: {reason}"),
        }
    }
}

impl error::Error for Error {}

impl Error {
    /// What the device refuses. Its library says it over many lines, for who writes a program: what was
    /// asked for, then each cause, then advice about its own functions.
    pub(crate) fn unsupported(error: &wgpu::Error) -> Self {
        let first = error::Error::source(error);
        let causes = iter::successors(first, |error| error.source());
        let causes = causes.filter_map(|error| {
            let said = error.to_string();
            said.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
        });
        let causes: Vec<_> = causes.collect();
        let whole = error.to_string();
        Self::Unsupported {
            what: match causes.is_empty() {
                true => whole.split_whitespace().collect::<Vec<_>>().join(" "),
                false => causes.join(": "),
            },
            whole,
        }
    }

    /// All that is known of it, when there is more than what it says.
    pub fn whole(&self) -> Option<&str> {
        match self {
            Self::Unsupported { what, whole } if what != whole => Some(whole),
            _ => None,
        }
    }
}

/// Makes things on the device, or says that its memory is full.
pub(crate) fn with_memory<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Result<T, Error> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let made = make();
    match pollster::block_on(scope.pop()) {
        Some(error) => Err(Error::Memory(error.to_string())),
        None => Ok(made),
    }
}

/// The same for pipelines: a device that was opened by someone else may have less than they need.
pub(crate) fn with_support<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Result<T, Error> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = with_memory(device, make);
    match pollster::block_on(scope.pop()) {
        Some(error) => Err(Error::unsupported(&error)),
        None => made,
    }
}

/// How often the device is asked whether it is done.
const LOOK: Duration = Duration::from_millis(1);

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

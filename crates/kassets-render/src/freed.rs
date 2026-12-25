//! What is freed goes back to the system. The allocator of glibc keeps much of it for the next time:
//! each thread that decodes has its own part of the memory, where what is freed stays under what is
//! still held; and once a large block was freed, it no longer gives the next ones of that size back
//! at once.

/// From now on, a block of 128 KB or more is asked of the system, and given back as soon as it is
/// freed: the pixels of a texture are such blocks. It is what glibc does until the first of them is
/// freed. To call as the program starts, before any other thread.
pub fn give_large_back() {
    system::give_large_back();
}

/// Gives back what is free between the blocks that are held. It may take some milliseconds, during
/// which another thread that asks for memory may wait: only once a long work is over.
pub(crate) fn give_back() {
    system::give_back();
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod system {
    use std::ffi::c_int;

    /// Of `malloc.h`, where it is the same on every machine.
    const M_MMAP_THRESHOLD: c_int = -3;
    /// The value it has at first. Said once, it no longer moves.
    const LARGE: c_int = 128 << 10;

    // SAFETY: these are the declarations of `malloc.h`. Both take numbers and no pointer, whatever
    // the numbers are, and neither moves nor frees what is held.
    unsafe extern "C" {
        safe fn mallopt(option: c_int, value: c_int) -> c_int;
        safe fn malloc_trim(kept: usize) -> c_int;
    }

    pub fn give_large_back() {
        // One that refuses goes on as before.
        mallopt(M_MMAP_THRESHOLD, LARGE);
    }

    pub fn give_back() {
        // It says whether there was something to give.
        malloc_trim(0);
    }
}

/// Another allocator has its own ways.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod system {
    pub fn give_large_back() {}

    pub fn give_back() {}
}

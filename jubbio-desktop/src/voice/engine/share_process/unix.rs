//! Private POSIX shared memory for the worker's latest I420 preview.
//! The name vanishes before launch. Only this child inherits the descriptor.
use std::{
    ffi::CString,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    os::unix::process::CommandExt,
    process::{Child, Command},
    ptr::NonNull,
};

pub(super) struct Mapping {
    address: NonNull<u8>,
    size: usize,
}

// Each side has its own view and a single owner. The slot's acquire/release
// flag transfers exclusive access to the payload between processes.
unsafe impl Send for Mapping {}

impl Mapping {
    pub(super) fn address(&self) -> *mut u8 {
        self.address.as_ptr()
    }

    fn map(fd: RawFd, size: usize) -> io::Result<Self> {
        let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
        if unsafe { libc::fstat(fd, stat.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe { stat.assume_init().st_size } < size as libc::off_t {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short preview mapping"));
        }
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let address = NonNull::new(ptr.cast::<u8>()).ok_or_else(|| io::Error::other("null preview view"))?;
        Ok(Self { address, size })
    }

    pub(super) fn open(handle: usize, size: usize) -> io::Result<Self> {
        let fd = RawFd::try_from(handle).map_err(|_| io::Error::other("invalid preview descriptor"))?;
        if fd < 3 {
            return Err(io::Error::other("invalid preview descriptor"));
        }
        let result = Self::map(fd, size);
        // Only the inherited descriptor belongs to this path. The mapping
        // remains valid after closing it and cannot leak to pactl/parec.
        if result.is_ok() {
            unsafe {
                libc::close(fd);
            }
        }
        result
    }

    pub(super) fn launch(mut cmd: Command, size: usize, nonce: u64) -> io::Result<(Child, Self, usize)> {
        let name = CString::new(format!("/jubbio-{nonce:016x}")).unwrap();
        let raw = unsafe { libc::shm_open(name.as_ptr(), libc::O_RDWR | libc::O_CREAT | libc::O_EXCL, 0o600) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        if unsafe { libc::shm_unlink(name.as_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if raw < 3 {
            return Err(io::Error::other("standard descriptor unavailable"));
        }
        if unsafe { libc::ftruncate(raw, size as libc::off_t) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mapping = Self::map(fd.as_raw_fd(), size)?;
        // POSIX shm_open sets CLOEXEC. Clear it only between fork and exec,
        // never in the multithreaded parent. fcntl is async-signal-safe.
        unsafe {
            cmd.pre_exec(move || {
                if libc::fcntl(raw, libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        Ok((child, mapping, raw as usize))
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.address.as_ptr().cast(), self.size);
        }
    }
}

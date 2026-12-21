use std::io;

pub(super) const BUDGET_MIB: usize = 512;
const BUDGET_BYTES: usize = BUDGET_MIB * 1024 * 1024;

#[cfg(not(windows))]
pub(super) struct Limit;

#[cfg(windows)]
pub(super) type Limit = std::os::windows::io::OwnedHandle;

#[cfg(all(unix, not(target_os = "openbsd")))]
pub(super) fn limit() -> io::Result<Limit> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

    let budget = BUDGET_BYTES as u64;
    #[cfg(target_os = "macos")]
    let budget = initial_address_space()? + budget;

    let inherited = getrlimit(Resource::As);
    let ceiling = inherited
        .current
        .map_or(budget, |current| current.min(budget));
    setrlimit(
        Resource::As,
        Rlimit {
            current: Some(ceiling),
            maximum: Some(ceiling),
        },
    )?;
    Ok(Limit)
}

#[cfg(target_os = "macos")]
fn initial_address_space() -> io::Result<u64> {
    use std::mem::{MaybeUninit, size_of};

    let mut info = MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: proc_pidinfo gets a writable buffer of the advertised size for this flavor.
    let written = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return Err(io::Error::other(
            "Cannot measure the parser worker's initial address space",
        ));
    }
    // Darwin reserves substantial virtual address space before main, including shared mappings.
    // SAFETY: proc_pidinfo returned the full size of proc_taskinfo.
    Ok(unsafe { info.assume_init() }.pti_virtual_size)
}

#[cfg(windows)]
pub(super) fn limit() -> io::Result<Limit> {
    use std::{
        mem::size_of,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr,
    };
    use windows_sys::Win32::System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
            JOBOBJECT_BASIC_LIMIT_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Threading::GetCurrentProcess,
    };

    // SAFETY: null arguments create an unnamed job with default attributes.
    let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateJobObjectW returned a new, owned handle.
    let job = unsafe { OwnedHandle::from_raw_handle(handle) };
    let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: JOB_OBJECT_LIMIT_PROCESS_MEMORY,
            ..Default::default()
        },
        ProcessMemoryLimit: BUDGET_BYTES,
        ..Default::default()
    };
    // SAFETY: the live job handle and the extended limit structure match the information class.
    if unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
            || AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) == 0
    } {
        return Err(io::Error::last_os_error());
    }
    Ok(job)
}

#[cfg(any(not(any(unix, windows)), target_os = "openbsd"))]
pub(super) fn limit() -> io::Result<Limit> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Parser worker memory limits are unavailable on this platform",
    ))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn inherited_memory_ceiling_is_preserved_in_an_isolated_process() {
        const CHILD: &str = "PYSCULPT_TEST_MEMORY_CEILING";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "worker::memory::tests::inherited_memory_ceiling_is_preserved_in_an_isolated_process"])
                .env(CHILD, "1")
                .status().unwrap();
            assert!(status.success());
            return;
        }
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        // Leave 64 MiB above the process's existing mappings; no large allocation is needed.
        let inherited = initial_address_space().unwrap() + 64 * 1024 * 1024;
        setrlimit(
            Resource::As,
            Rlimit {
                current: Some(inherited),
                maximum: Some(inherited),
            },
        )
        .unwrap();
        let _limit = limit().unwrap();
        let actual = getrlimit(Resource::As);
        assert_eq!(actual.current, Some(inherited));
        assert_eq!(actual.maximum, Some(inherited));
    }
}

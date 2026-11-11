//! The macOS kernel readers (libproc and `sysctl`).

use crate::Proof;

/// A process's `proc_bsdinfo`; None when there is no such process (or it is not ours to read).
fn bsdinfo(pid: i32) -> Option<libc::proc_bsdinfo> {
    if pid <= 0 {
        return None;
    }
    // SAFETY: proc_pidinfo writes at most `size` bytes into the zeroed struct we own.
    unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let n = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        );
        (n == size).then_some(info)
    }
}

/// A process's start, in seconds since the epoch; None when there is no such process (or it is not ours to
/// read).
pub fn start_secs(pid: i32) -> Option<u64> {
    bsdinfo(pid).map(|i| i.pbi_start_tvsec)
}

/// A process's parent; None when there is no such process.
pub fn parent(pid: i32) -> Option<i32> {
    bsdinfo(pid).map(|i| i.pbi_ppid as i32)
}

/// Whether `pid` is still the process that started at `recorded` (seconds since the epoch).
pub fn prove(pid: i32, recorded: u64) -> Proof {
    match start_secs(pid) {
        None => Proof::Gone,
        Some(s) if s == recorded => Proof::Same,
        Some(s) => Proof::Reused { now_started: s },
    }
}

/// A process's current directory; None when there is no such process or it is not ours to read.
pub fn cwd(pid: i32) -> Option<String> {
    // SAFETY: proc_pidinfo writes at most `size` bytes into the zeroed struct we own.
    let info = unsafe {
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        let n = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        );
        if n != size {
            return None;
        }
        info
    };
    let raw: Vec<u8> = info
        .pvi_cdir
        .vip_path
        .iter()
        .flatten()
        .map(|&c| c as u8)
        .collect();
    let path = std::ffi::CStr::from_bytes_until_nul(&raw)
        .ok()?
        .to_str()
        .ok()?;
    (!path.is_empty()).then(|| path.to_owned())
}

/// The processes whose parent is `pid`.
pub fn children(pid: i32) -> Vec<i32> {
    let mut buf = vec![0 as libc::pid_t; 1024];
    let bytes = (buf.len() * std::mem::size_of::<libc::pid_t>()) as libc::c_int;
    // SAFETY: the kernel writes at most `bytes` into the buffer we own, and returns how many pids it wrote.
    let n = unsafe { libc::proc_listchildpids(pid, buf.as_mut_ptr().cast(), bytes) };
    buf.truncate(n.max(0) as usize);
    buf
}

/// A process's arguments as it received them (`KERN_PROCARGS2`): `ps` prints a newline in one as `\012`.
pub fn args(pid: i32) -> Option<Vec<String>> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0usize;
    // SAFETY: the first call writes only the size; the second at most `size` bytes into the buffer we own.
    let mut buf = unsafe {
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        let mut buf = vec![0u8; size];
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        buf
    };
    buf.truncate(size);
    // argc, the executable's path, NUL padding, then argc NUL-terminated arguments (the environment after them).
    let argc = i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?) as usize;
    let rest = &buf[4..];
    let path_end = rest.iter().position(|&b| b == 0)?;
    let first = path_end + rest[path_end..].iter().position(|&b| b != 0)?;
    Some(
        rest[first..]
            .split(|&b| b == 0)
            .take(argc)
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect(),
    )
}

/// `struct vnode_fdinfowithpath` (`<sys/proc_info.h>`): a `proc_fileinfo` (24 bytes), then the vnode and its path.
#[repr(C)]
struct FdPath {
    pfi: [u64; 3],
    pvip: libc::vnode_info_path,
}
const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;

/// The file a process's standard output is open on; None when it is not a file (a pipe, a terminal).
pub fn stdout_path(pid: i32) -> Option<std::path::PathBuf> {
    // SAFETY: proc_pidfdinfo writes at most `size` bytes into the zeroed struct we own.
    let info = unsafe {
        let mut info: FdPath = std::mem::zeroed();
        let size = std::mem::size_of::<FdPath>() as libc::c_int;
        if libc::proc_pidfdinfo(
            pid,
            1,
            PROC_PIDFDVNODEPATHINFO,
            (&mut info as *mut FdPath).cast(),
            size,
        ) != size
        {
            return None;
        }
        info
    };
    let raw: Vec<u8> = info
        .pvip
        .vip_path
        .iter()
        .flatten()
        .map(|&c| c as u8)
        .collect();
    let path = std::ffi::CStr::from_bytes_until_nul(&raw)
        .ok()?
        .to_str()
        .ok()?;
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lstart_utc, parse_lstart};

    #[test]
    fn our_own_start_matches_what_ps_prints() {
        // The kernel's start for this test process, against `ps` in the format the registry uses.
        let me = std::process::id() as i32;
        let secs = start_secs(me).expect("our own process");
        let out = std::process::Command::new("ps")
            .args(["-o", "lstart=", "-p", &me.to_string()])
            .env("LC_ALL", "C")
            .env("TZ", "UTC")
            .output()
            .unwrap();
        let ps = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        assert_eq!(lstart_utc(secs), ps);
        assert_eq!(parse_lstart(&ps), Some(secs));
        assert_eq!(prove(me, secs), Proof::Same);
        assert_eq!(prove(me, secs - 1), Proof::Reused { now_started: secs });
    }

    #[test]
    fn a_pid_with_no_process_is_gone() {
        assert_eq!(start_secs(0), None);
        assert_eq!(start_secs(-1), None);
        // pid_max on macOS is 99998; this pid is never handed out.
        assert_eq!(prove(99_999_999, 1), Proof::Gone);
    }

    #[test]
    fn our_parent_and_cwd_are_readable() {
        let me = std::process::id() as i32;
        assert_eq!(parent(me), Some(unsafe { libc::getppid() }));
        let cwd = cwd(me).expect("our own cwd");
        assert_eq!(
            std::fs::canonicalize(cwd).unwrap(),
            std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap()
        );
    }
}

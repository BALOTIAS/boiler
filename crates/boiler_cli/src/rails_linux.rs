//! `boiler __rails-exec`: OS enforcement of `--read-only` / `--dry-run` / `--no-net` on Linux.
//!
//! The runner starts the compiled script as `boiler __rails-exec [--deny-write] [--no-net]
//! [--writable <file>] -- <bin> <args>`. This process restricts itself with Landlock (file
//! writes) and a seccomp filter (sockets, metadata changes), then execs `<bin>`, so the pid the
//! runner waits on and kills stays the same. Both restrictions are inherited by every child
//! process. Every rail enters a Landlock domain, which also scopes ptrace to the sandbox. If
//! either cannot be applied the script does not run.

use anyhow::{anyhow, bail, Result};
use libc::{c_long, sock_filter};
use std::fs::File;
use std::mem::offset_of;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

// Landlock uapi (linux/landlock.h). libc has the syscall numbers but not these.
const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1 << 0;
const LANDLOCK_RULE_PATH_BENEATH: libc::c_int = 1;
const FS_WRITE_FILE: u64 = 1 << 1;
const FS_REMOVE_DIR: u64 = 1 << 4;
const FS_REMOVE_FILE: u64 = 1 << 5;
const FS_MAKE_CHAR: u64 = 1 << 6;
const FS_MAKE_DIR: u64 = 1 << 7;
const FS_MAKE_REG: u64 = 1 << 8;
const FS_MAKE_SOCK: u64 = 1 << 9;
const FS_MAKE_FIFO: u64 = 1 << 10;
const FS_MAKE_BLOCK: u64 = 1 << 11;
const FS_MAKE_SYM: u64 = 1 << 12;
const FS_REFER: u64 = 1 << 13; // ABI 2
const FS_TRUNCATE: u64 = 1 << 14; // ABI 3

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

/// Device files a normal program writes to. Not all of /dev: that would include /dev/shm.
const DEV_WRITABLE: &[&str] = &[
    "/dev/null",
    "/dev/zero",
    "/dev/full",
    "/dev/tty",
    "/dev/ptmx",
    "/dev/pts",
];

// Syscalls newer than libc's tables. Numbers are shared by x86_64 and aarch64.
const SYS_FCHMODAT2: c_long = 452;
const SYS_SETXATTRAT: c_long = 463;
const SYS_REMOVEXATTRAT: c_long = 466;
const SYS_FILE_SETATTR: c_long = 469;

// Inode flag ioctls (chattr), _IOW('f', 2, long) and _IOW('X', 32, struct fsxattr). Same
// encoding on x86_64 and aarch64.
const FS_IOC_SETFLAGS: u32 = 0x4008_6602;
const FS_IOC_FSSETXATTR: u32 = 0x401C_5820;

#[cfg(target_arch = "x86_64")]
mod arch {
    use libc::c_long;
    pub const AUDIT_ARCH: u32 = 0xC000_003E; // AUDIT_ARCH_X86_64
    /// Syscall numbers at or above this are the x32 ABI, which has its own table.
    pub const X32_SYSCALL_BIT: Option<u32> = Some(0x4000_0000);
    /// Metadata syscalls that only exist on x86_64 (aarch64 has the *at forms only).
    pub const LEGACY_METADATA: &[c_long] = &[
        libc::SYS_chmod,
        libc::SYS_chown,
        libc::SYS_lchown,
        libc::SYS_utime,
        libc::SYS_utimes,
        libc::SYS_futimesat,
    ];
}

#[cfg(target_arch = "aarch64")]
mod arch {
    use libc::c_long;
    pub const AUDIT_ARCH: u32 = 0xC000_00B7; // AUDIT_ARCH_AARCH64
    pub const X32_SYSCALL_BIT: Option<u32> = None;
    pub const LEGACY_METADATA: &[c_long] = &[];
}

/// No filter is written for other CPUs: `restrict` refuses, so the script does not run.
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
mod arch {
    use libc::c_long;
    pub const AUDIT_ARCH: u32 = 0;
    pub const X32_SYSCALL_BIT: Option<u32> = None;
    pub const LEGACY_METADATA: &[c_long] = &[];
}

const METADATA: &[c_long] = &[
    libc::SYS_fchmod,
    libc::SYS_fchmodat,
    SYS_FCHMODAT2,
    libc::SYS_fchown,
    libc::SYS_fchownat,
    libc::SYS_utimensat,
    libc::SYS_setxattr,
    libc::SYS_lsetxattr,
    libc::SYS_fsetxattr,
    SYS_SETXATTRAT,
    libc::SYS_removexattr,
    libc::SYS_lremovexattr,
    libc::SYS_fremovexattr,
    SYS_REMOVEXATTRAT,
    SYS_FILE_SETATTR,
];

/// Entry point for `boiler __rails-exec`. Never returns: it execs the target or exits non-zero.
pub fn rails_exec(args: &[String]) -> ! {
    let mut deny_write = false;
    let mut no_net = false;
    let mut writable: Option<&str> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--deny-write" => deny_write = true,
            "--no-net" => no_net = true,
            "--writable" => writable = it.next().map(String::as_str),
            "--" => break,
            other => die(126, &format!("__rails-exec: unknown argument {other}")),
        }
    }
    let rest: Vec<&String> = it.collect();
    let Some((bin, bin_args)) = rest.split_first() else {
        die(126, "__rails-exec: missing program")
    };
    if let Err(e) = restrict(deny_write, no_net, writable.map(Path::new)) {
        die(
            126,
            &format!(
                "boiler: cannot enforce --read-only/--dry-run/--no-net here: {e}. \
                 Set BOILER_RAILS=static to run with the source scan only."
            ),
        );
    }
    let err = Command::new(bin).args(bin_args).exec();
    die(127, &format!("boiler: failed to execute {bin}: {err}"))
}

fn die(code: i32, msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

fn sys(ret: c_long, what: &str) -> Result<c_long> {
    if ret < 0 {
        bail!("{what} failed: {}", std::io::Error::last_os_error());
    }
    Ok(ret)
}

fn restrict(deny_write: bool, no_net: bool, writable: Option<&Path>) -> Result<()> {
    if arch::AUDIT_ARCH == 0 {
        bail!("no seccomp filter for this CPU architecture");
    }
    // SAFETY: prctl with integer arguments only. Required for unprivileged Landlock and seccomp,
    // and stops setuid binaries from regaining privileges.
    let r = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
    sys(r as c_long, "prctl(PR_SET_NO_NEW_PRIVS)")?;
    // Always enter a Landlock domain: it also stops ptrace and /proc/<pid>/mem access to
    // processes outside the sandbox, which could otherwise do the network I/O for --no-net.
    let abi = landlock(deny_write, writable)?;
    seccomp(deny_write, no_net, abi)
}

/// With `deny_write`, restricts every write-type filesystem right the kernel knows, except on
/// `writable` and `DEV_WRITABLE`; without it, allows them all on `/`. Reads and execution stay
/// unrestricted. Returns the Landlock ABI version.
fn landlock(deny_write: bool, writable: Option<&Path>) -> Result<c_long> {
    // SAFETY: the VERSION query takes no attribute pointer (NULL, size 0).
    let abi = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    let abi = sys(abi, "Landlock (landlock_create_ruleset)")?;

    let mut handled = FS_WRITE_FILE
        | FS_REMOVE_DIR
        | FS_REMOVE_FILE
        | FS_MAKE_CHAR
        | FS_MAKE_DIR
        | FS_MAKE_REG
        | FS_MAKE_SOCK
        | FS_MAKE_FIFO
        | FS_MAKE_BLOCK
        | FS_MAKE_SYM;
    if abi >= 2 {
        handled |= FS_REFER;
    }
    if abi >= 3 {
        handled |= FS_TRUNCATE;
    }
    let attr = RulesetAttr {
        handled_access_fs: handled,
    };
    // SAFETY: `attr` is a live, correctly sized landlock_ruleset_attr prefix.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr as *const RulesetAttr,
            std::mem::size_of::<RulesetAttr>(),
            0u32,
        )
    };
    let fd = sys(fd, "landlock_create_ruleset")?;
    // SAFETY: the kernel just returned this fd and nothing else owns it.
    let ruleset = unsafe { OwnedFd::from_raw_fd(fd as i32) };

    let o_path = |p: &str| {
        File::options()
            .read(true)
            .custom_flags(libc::O_PATH)
            .open(p)
    };
    let allow_file_write = handled & (FS_WRITE_FILE | FS_TRUNCATE);
    let mut allowed: Vec<(File, u64)> = Vec::new();
    if !deny_write {
        // No write rail: one rule on / gives every right back, so only the domain itself applies.
        let root = o_path("/").map_err(|e| anyhow!("cannot open /: {e}"))?;
        allowed.push((root, handled));
    } else {
        if let Some(w) = writable {
            // Landlock rules need an existing file: create it empty before restricting.
            let f = File::options()
                .append(true)
                .create(true)
                .open(w)
                .map_err(|e| anyhow!("cannot create {}: {e}", w.display()))?;
            allowed.push((f, allow_file_write));
        }
        for dev in DEV_WRITABLE {
            if let Ok(f) = o_path(dev) {
                allowed.push((f, allow_file_write));
            }
        }
    }
    for (f, access) in &allowed {
        let rule = PathBeneathAttr {
            allowed_access: *access,
            parent_fd: f.as_raw_fd(),
        };
        // SAFETY: `rule` is a live landlock_path_beneath_attr and both fds are open.
        let r = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                ruleset.as_raw_fd(),
                LANDLOCK_RULE_PATH_BENEATH,
                &rule as *const PathBeneathAttr,
                0u32,
            )
        };
        sys(r, "landlock_add_rule")?;
    }
    // SAFETY: integer arguments only; the ruleset fd is open.
    let r = unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset.as_raw_fd(), 0u32) };
    sys(r, "landlock_restrict_self")?;
    Ok(abi)
}

fn stmt(code: u32, k: u32) -> sock_filter {
    sock_filter {
        code: code as u16,
        jt: 0,
        jf: 0,
        k,
    }
}

fn jump(op: u32, k: u32, jt: u8, jf: u8) -> sock_filter {
    sock_filter {
        code: (libc::BPF_JMP | op | libc::BPF_K) as u16,
        jt,
        jf,
        k,
    }
}

fn load(offset: usize) -> sock_filter {
    stmt(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, offset as u32)
}

fn ret(action: u32) -> sock_filter {
    stmt(libc::BPF_RET | libc::BPF_K, action)
}

/// Offset of the low 32 bits of syscall argument `i` (both supported arches are little-endian).
fn arg_lo(i: usize) -> usize {
    offset_of!(libc::seccomp_data, args) + 8 * i
}

/// Installs a seccomp-BPF filter that returns EPERM for what Landlock does not cover.
fn seccomp(deny_write: bool, no_net: bool, landlock_abi: c_long) -> Result<()> {
    let nr = offset_of!(libc::seccomp_data, nr);
    let eperm = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
    let kill = libc::SECCOMP_RET_KILL_PROCESS;

    // A foreign arch (e.g. 32-bit compat) has a different syscall table: kill the process.
    let mut f = vec![
        load(offset_of!(libc::seccomp_data, arch)),
        jump(libc::BPF_JEQ, arch::AUDIT_ARCH, 1, 0),
        ret(kill),
        load(nr),
    ];
    if let Some(x32) = arch::X32_SYSCALL_BIT {
        f.extend([jump(libc::BPF_JGE, x32, 0, 1), ret(kill)]);
    }

    // io_uring can open sockets and files without the syscalls below.
    let mut denied = vec![libc::SYS_io_uring_setup];
    if no_net {
        denied.push(libc::SYS_socket);
    }
    if deny_write {
        denied.extend_from_slice(METADATA);
        denied.extend_from_slice(arch::LEGACY_METADATA);
        if landlock_abi < 3 {
            // Landlock handles truncate(2) from ABI 3 on.
            denied.push(libc::SYS_truncate);
        }
    }
    for n in denied {
        f.extend([jump(libc::BPF_JEQ, n as u32, 0, 1), ret(eperm)]);
    }

    // `nr == n && (u32)args[i] == v` -> EPERM, then reload nr for the next check. Only the low
    // 32 bits are compared because the kernel reads these arguments as int.
    let mut deny_arg = |n: c_long, i: usize, v: u32| {
        f.extend([
            jump(libc::BPF_JEQ, n as u32, 0, 3),
            load(arg_lo(i)),
            jump(libc::BPF_JEQ, v, 0, 1),
            ret(eperm),
            load(nr),
        ])
    };
    if deny_write && !no_net {
        // A local daemon (docker.sock, the D-Bus user bus behind `systemd-run --user`) would
        // write on the script's behalf. socketpair(2) stays allowed.
        deny_arg(libc::SYS_socket, 0, libc::AF_UNIX as u32);
    }
    if deny_write {
        // Inode flags are metadata, which Landlock does not cover.
        deny_arg(libc::SYS_ioctl, 1, FS_IOC_SETFLAGS);
        deny_arg(libc::SYS_ioctl, 1, FS_IOC_FSSETXATTR);
    }
    // Pushing input into the terminal would make the user's shell run commands unsandboxed.
    deny_arg(libc::SYS_ioctl, 1, libc::TIOCSTI as u32);

    f.push(ret(libc::SECCOMP_RET_ALLOW));

    let prog = libc::sock_fprog {
        len: f.len() as u16,
        filter: f.as_mut_ptr(),
    };
    // SAFETY: `prog` points at `f`, which outlives the call; the kernel copies the program.
    let r = unsafe {
        libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            0u32,
            &prog as *const libc::sock_fprog,
        )
    };
    sys(r, "seccomp(SECCOMP_SET_MODE_FILTER)")?;
    Ok(())
}

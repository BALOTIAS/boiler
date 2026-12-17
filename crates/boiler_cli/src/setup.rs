use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

fn create_dir_symlink(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(src, dst)
    }
}

pub const PRELUDE_LIB_NAME: &str = if cfg!(target_os = "macos") {
    "libboiler_prelude.dylib"
} else if cfg!(target_os = "windows") {
    "boiler_prelude.dll"
} else {
    "libboiler_prelude.so"
};

#[derive(Clone, Debug)]
pub struct ToolchainInfo {
    pub source: String,
    pub root_dir: Option<PathBuf>,
    pub rustc_bin: PathBuf,
    pub prelude_dir: PathBuf,
    pub sysroot_lib_dir: PathBuf,
    pub linker_bin: Option<PathBuf>,
    pub manifest_version: Option<String>,
    pub manifest_linker: Option<String>,
}

pub fn default_setup_dest() -> Result<PathBuf> {
    if let Ok(p) = env::var("BOILER_HOME") {
        if !p.trim().is_empty() {
            return Ok(PathBuf::from(p));
        }
    }
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .context("HOME/USERPROFILE environment variable not set")?;
    Ok(PathBuf::from(home).join(".cache/boiler"))
}

#[cfg(any(windows, test))]
fn strip_windows_verbatim_str(s: &str) -> String {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.to_string()
    }
}

/// Strip Windows `\\?\` verbatim UNC prefixes that break `PATH` DLL loading and tooling.
pub fn strip_windows_verbatim(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(strip_windows_verbatim_str(&p.to_string_lossy()))
    }
    #[cfg(not(windows))]
    {
        p
    }
}

fn find_libstd_dir(rustlib_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(rustlib_dir).ok()?;
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let lib_dir = entry.path().join("lib");
        if let Ok(libs) = fs::read_dir(&lib_dir) {
            if libs.flatten().any(|f| {
                let n = f.file_name();
                let s = n.to_string_lossy();
                (s.starts_with("libstd-") || (cfg!(windows) && s.starts_with("std-")))
                    && (s.ends_with(".dylib") || s.ends_with(".so") || s.ends_with(".dll"))
            }) {
                let triple = entry.file_name().to_string_lossy().into_owned();
                candidates.push((triple, strip_windows_verbatim(lib_dir)));
            }
        }
    }
    if let Some((_, matched)) = candidates
        .iter()
        .find(|(triple, _)| triple.starts_with(env::consts::ARCH))
    {
        return Some(matched.clone());
    }
    candidates.into_iter().next().map(|(_, dir)| dir)
}

#[cfg(test)]
thread_local!(static CC_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// Spawns a shell (about 2.5 ms on macOS): call it only when its answer picks a linker.
fn system_cc_exists() -> bool {
    #[cfg(test)]
    CC_PROBES.with(|c| c.set(c.get() + 1));
    Command::new("sh")
        .arg("-c")
        .arg("command -v cc >/dev/null 2>&1 || command -v clang >/dev/null 2>&1")
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// A string field of `<dir>/manifest.json` (bundle or Windows zip), if present.
pub fn manifest_field(dir: &Path, key: &str) -> Option<String> {
    let txt = fs::read_to_string(dir.join("manifest.json")).ok()?;
    let val: Value = serde_json::from_str(&txt).ok()?;
    val.get(key)?.as_str().map(str::to_string)
}

/// The one decision whether this CLI may use the private bundle at `root` (the toolchain and the
/// worker both ask here, so they never disagree). A bundle is built for one boiler release.
/// Returns the bundle's libstd dir.
fn check_private_bundle(root: &Path) -> Result<PathBuf> {
    let cli = env!("CARGO_PKG_VERSION");
    let bundle = manifest_field(root, "boiler_version");
    if let Some(new) = bundle
        .as_deref()
        .filter(|b| crate::update::is_newer(b, cli))
    {
        bail!(
            "boiler {new} is installed, but this process is still boiler {cli}. Restart the assistant session that uses it; if this is a new session or a shell, run `boiler update`"
        );
    }
    if bundle.as_deref() != Some(cli) {
        bail!(
            "the toolchain bundle at {} is for boiler {}, this is boiler {cli}; run `boiler setup --auto`",
            root.display(),
            bundle.as_deref().unwrap_or("unknown")
        );
    }
    let rustc_bin = root.join(if cfg!(windows) {
        "bin/rustc.exe"
    } else {
        "bin/rustc"
    });
    if !rustc_bin.is_file() {
        bail!("missing rustc binary at {}", rustc_bin.display());
    }
    let prelude_dir = root.join("prelude");
    if !prelude_dir.join(PRELUDE_LIB_NAME).is_file() {
        bail!("missing {} at {}", PRELUDE_LIB_NAME, prelude_dir.display());
    }
    let rustlib_dir = root.join("lib/rustlib");
    find_libstd_dir(&rustlib_dir).ok_or_else(|| {
        anyhow!(
            "missing libstd shared library under {}",
            rustlib_dir.display()
        )
    })
}

/// The private bundle root (see `private_toolchain_root`) when this CLI may use it.
pub fn usable_private_toolchain_root() -> Option<PathBuf> {
    private_toolchain_root().filter(|root| check_private_bundle(root).is_ok())
}

fn load_toolchain_from_root(root: &Path, source: &str) -> Result<ToolchainInfo> {
    let sysroot_lib_dir = check_private_bundle(root)?;
    let rustc_bin = root.join(if cfg!(windows) {
        "bin/rustc.exe"
    } else {
        "bin/rustc"
    });
    let prelude_dir = strip_windows_verbatim(root.join("prelude"));
    let manifest_version = manifest_field(root, "version");
    let manifest_linker = manifest_field(root, "linker");

    let force_bundled = env::var("BOILER_USE_BUNDLED_LINKER")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false);

    let mut linker_bin = None;
    if let Some(ref l) = manifest_linker {
        let candidate = root.join("bin").join(l);
        if candidate.is_file() && (force_bundled || l == "rust-lld" || !system_cc_exists()) {
            linker_bin = Some(candidate);
        }
    }
    // Every released bundle says "system" and ships no fallback linker: then there is nothing to
    // choose and no reason to probe for cc on each toolchain resolution (each warm run).
    if linker_bin.is_none() {
        linker_bin = ["zig-cc", "rust-lld"]
            .iter()
            .map(|cand| root.join("bin").join(cand))
            .find(|p| p.is_file())
            .filter(|_| force_bundled || !system_cc_exists());
    }

    Ok(ToolchainInfo {
        source: source.to_string(),
        root_dir: Some(root.to_path_buf()),
        rustc_bin,
        prelude_dir,
        sysroot_lib_dir,
        linker_bin,
        manifest_version,
        manifest_linker,
    })
}

fn resolve_repo_prelude_dir() -> Result<PathBuf> {
    if let Ok(p) = env::var("BOILER_PRELUDE_DIR") {
        let pb = strip_windows_verbatim(PathBuf::from(p));
        if pb.join(PRELUDE_LIB_NAME).exists() {
            return Ok(pb);
        }
    }
    if let Ok(exe) = env::current_exe() {
        let exe = strip_windows_verbatim(fs::canonicalize(&exe).unwrap_or(exe));
        if let Some(exe_dir) = exe.parent() {
            if let Some(target_dir) = exe_dir.parent() {
                let candidate = strip_windows_verbatim(target_dir.join("prelude/release"));
                if candidate.join(PRELUDE_LIB_NAME).exists() {
                    return Ok(candidate);
                }
            }
            let same_dir = strip_windows_verbatim(exe_dir.to_path_buf());
            if same_dir.join(PRELUDE_LIB_NAME).exists() {
                return Ok(same_dir);
            }
        }
    }
    let cwd_candidate = strip_windows_verbatim(env::current_dir()?.join("target/prelude/release"));
    if cwd_candidate.join(PRELUDE_LIB_NAME).exists() {
        return Ok(cwd_candidate);
    }
    bail!(
        "Could not locate {PRELUDE_LIB_NAME}; run `scripts/build.sh`, `boiler setup`, or set BOILER_PRELUDE_DIR"
    );
}

fn is_arch_compatible_sysroot_libdir(dir: &Path) -> bool {
    if !cfg!(windows) {
        return true;
    }
    dir.parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|triple| triple.starts_with(env::consts::ARCH))
        .unwrap_or(true)
}

/// `rustc_version`: the verified rustc version the prelude needs; the cache is keyed on it so a
/// directory cached for another toolchain is never handed back.
fn resolve_system_sysroot_lib_dir(
    cache_root: &Path,
    rustc_version: Option<&str>,
    prelude_dir: &Path,
) -> Result<PathBuf> {
    if let Ok(p) = env::var("BOILER_SYSROOT_LIB_DIR") {
        let pb = strip_windows_verbatim(PathBuf::from(p));
        if pb.is_dir() {
            return Ok(pb);
        }
    }
    // The salt keeps a committed `.boiler_cache/` from pointing the runtime library path at its
    // own directory.
    let salt = crate::runner::fnv1a_64(crate::runner::local_cache_salt(prelude_dir).as_bytes());
    let cache_file = cache_root.join(match rustc_version {
        Some(v) => format!("sysroot_lib_dir-{v}-{salt}"),
        None => format!("sysroot_lib_dir-{salt}"),
    });
    if let Ok(cached) = fs::read_to_string(&cache_file) {
        let pb = strip_windows_verbatim(PathBuf::from(cached.trim()));
        if pb.is_dir() && is_arch_compatible_sysroot_libdir(&pb) {
            return Ok(pb);
        }
    }

    let resolved = if let Ok(out) = Command::new("rustc")
        .arg("--print")
        .arg("target-libdir")
        .output()
    {
        if out.status.success() {
            let pb =
                strip_windows_verbatim(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()));
            if pb.is_dir() {
                Some(pb)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let dir = match resolved {
        Some(pb) => pb,
        None => {
            let out = Command::new("rustc")
                .arg("--print")
                .arg("sysroot")
                .output()
                .context("failed to run `rustc --print sysroot`")?;
            if !out.status.success() {
                bail!("rustc --print sysroot failed");
            }
            let sysroot = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            let rustlib = sysroot.join("lib/rustlib");
            find_libstd_dir(&rustlib).ok_or_else(|| {
                anyhow!(
                    "could not find libstd shared library in {}",
                    rustlib.display()
                )
            })?
        }
    };

    fs::create_dir_all(cache_root)?;
    let _ = fs::write(&cache_file, dir.to_string_lossy().as_bytes());
    Ok(dir)
}

/// Root of the private toolchain bundle `resolve_toolchain` tries first: `BOILER_TOOLCHAIN_DIR`,
/// else `<setup dest>/current`, else none for a build tree. The path may not exist.
pub fn private_toolchain_root() -> Option<PathBuf> {
    match env::var("BOILER_TOOLCHAIN_DIR") {
        Ok(dir) if !dir.trim().is_empty() => Some(PathBuf::from(dir)),
        // A build tree has the same version as the installed release, so the version check
        // cannot tell them apart: it uses its own prelude and worker, never an installed bundle.
        _ if env::current_exe().is_ok_and(|exe| is_build_tree(&exe)) => None,
        _ => default_setup_dest().ok().map(|d| bundle_root_in(&d)),
    }
}

/// `<dest>/current`, or the bundle of this version when an update moved `current` on while this
/// process runs: `install_bundle_from_tarball` keeps the previous bundle for that.
fn bundle_root_in(dest: &Path) -> PathBuf {
    let cli = env!("CARGO_PKG_VERSION");
    let is_mine = |root: &Path| manifest_field(root, "boiler_version").as_deref() == Some(cli);
    let current = dest.join("current");
    if is_mine(&current) {
        return current;
    }
    fs::read_dir(dest.join("versions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .find(|root| is_mine(root))
        .unwrap_or(current)
}

/// `exe` sits in the layout `scripts/build.sh` makes: `target/release/boiler` next to
/// `target/prelude/release/libboiler_prelude.*`.
fn is_build_tree(exe: &Path) -> bool {
    let exe = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    exe.parent()
        .and_then(Path::parent)
        .is_some_and(|t| t.join("prelude/release").join(PRELUDE_LIB_NAME).is_file())
}

pub fn resolve_toolchain(cache_root: &Path) -> Result<ToolchainInfo> {
    if let Ok(dir) = env::var("BOILER_TOOLCHAIN_DIR") {
        if !dir.trim().is_empty() {
            return load_toolchain_from_root(Path::new(&dir), "BOILER_TOOLCHAIN_DIR");
        }
    }

    let mut bundle_err = None;
    // The same root `find_worker_bin` asks for, so toolchain and worker never disagree.
    if let Some(current) = private_toolchain_root() {
        if current.exists() {
            match load_toolchain_from_root(&current, "private_cache") {
                Ok(tc) => return Ok(tc),
                Err(e) => bundle_err = Some(e),
            }
        }
    }

    // An installed bundle we could not use explains the failure better than the system fallback.
    resolve_system_toolchain(cache_root).map_err(|e| bundle_err.unwrap_or(e))
}

/// Parse `rustc 1.100.1 (20ddd0171 2026-11-25)` to `1.100.1`.
fn rustc_version_number(full: &str) -> Option<&str> {
    let num = full.split_whitespace().nth(1)?;
    num.chars().next()?.is_ascii_digit().then_some(num)
}

/// A prelude built outside a bundle (the Windows zip) only loads into the exact rustc that built
/// it: its `manifest.json` names that rustc. Pin rustup to it and verify `rustc -V`.
fn ensure_prelude_rustc(prelude_dir: &Path) -> Result<Option<String>> {
    let Some(want) = manifest_field(prelude_dir, "rustc_version") else {
        return Ok(None);
    };
    let num = rustc_version_number(&want)
        .ok_or_else(|| {
            anyhow!(
                "invalid rustc_version `{want}` in {}/manifest.json",
                prelude_dir.display()
            )
        })?
        .to_string();
    if env::var_os("RUSTUP_TOOLCHAIN").is_none() {
        // rustup's `rustc` proxy (here and in every rustc this process spawns) picks this toolchain.
        env::set_var("RUSTUP_TOOLCHAIN", &num);
    }
    // ponytail: one `rustc -V` per resolution; cache it keyed on the rustc path if it shows up in timings.
    let got = Command::new("rustc")
        .arg("-V")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if got.as_deref() != Some(want.trim()) {
        bail!(
            "this build needs `{}`, found `{}`; install it with `rustup toolchain install {num}`",
            want.trim(),
            got.as_deref().unwrap_or("no working rustc")
        );
    }
    Ok(Some(num))
}

fn resolve_system_toolchain(cache_root: &Path) -> Result<ToolchainInfo> {
    let prelude_dir = resolve_repo_prelude_dir()?;
    let pinned = ensure_prelude_rustc(&prelude_dir)?;
    let sysroot_lib_dir =
        resolve_system_sysroot_lib_dir(cache_root, pinned.as_deref(), &prelude_dir)?;
    Ok(ToolchainInfo {
        source: "system_rustc".to_string(),
        root_dir: None,
        rustc_bin: PathBuf::from("rustc"),
        prelude_dir,
        sysroot_lib_dir,
        linker_bin: None,
        manifest_version: None,
        manifest_linker: None,
    })
}

/// Pure-Rust SHA-256 implementation so `boiler setup` verifies tarballs with zero external tools.
pub fn sha256_bytes(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        let vals = [a, b, c, d, e, f, g, hh];
        for (idx, v) in vals.into_iter().enumerate() {
            h[idx] = h[idx].wrapping_add(v);
        }
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f =
        fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(sha256_bytes(&buf))
}

fn install_bundle_from_tarball(
    tarball: &Path,
    expected_sha256: Option<&str>,
    dest: &Path,
) -> Result<ToolchainInfo> {
    if !tarball.is_file() {
        bail!("bundle file not found: {}", tarball.display());
    }
    if let Some(expected) = expected_sha256 {
        let actual = sha256_file(tarball)?;
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            bail!(
                "SHA-256 mismatch for {}: expected {expected}, got {actual}",
                tarball.display()
            );
        }
    }

    let versions_dir = dest.join("versions");
    fs::create_dir_all(&versions_dir)?;
    let staging = versions_dir.join(format!(".tmp_{}", std::process::id()));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(tarball)
        .arg("-C")
        .arg(&staging)
        .status()
        .context("failed to run tar -xzf")?;
    if !status.success() {
        let _ = fs::remove_dir_all(&staging);
        bail!("tar extraction failed for {}", tarball.display());
    }

    // Handle tarballs that either unpack directly or wrap in a single top-level directory.
    let unpacked_root =
        if staging.join("manifest.json").is_file() || staging.join("bin/rustc").is_file() {
            staging.clone()
        } else {
            let mut subdirs = Vec::new();
            for entry in fs::read_dir(&staging)? {
                let p = entry?.path();
                if p.is_dir() {
                    subdirs.push(p);
                }
            }
            if subdirs.len() == 1 {
                subdirs.remove(0)
            } else {
                let _ = fs::remove_dir_all(&staging);
                bail!(
                    "invalid bundle layout in {}: missing manifest.json / bin/rustc",
                    tarball.display()
                );
            }
        };

    // Reject a bundle this CLI cannot use before it replaces a working install of the same name.
    if let Err(e) = check_private_bundle(&unpacked_root) {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }

    let mut version = "local".to_string();
    if let Ok(txt) = fs::read_to_string(unpacked_root.join("manifest.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
            if let Some(v) = val.get("version").and_then(|v| v.as_str()) {
                let sanitized: String = v
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                if !sanitized.is_empty() {
                    version = sanitized;
                }
            }
        }
    }

    // With the boiler version in the name, a new release does not replace the files of the one
    // before, which can have the same rustc.
    let final_dir = versions_dir.join(format!("{}-{version}", env!("CARGO_PKG_VERSION")));
    let current_link = dest.join("current");
    let previous = fs::canonicalize(&current_link).ok();
    if final_dir.exists() {
        fs::remove_dir_all(&final_dir)?;
    }
    fs::rename(&unpacked_root, &final_dir)?;
    if staging.exists() && staging != unpacked_root {
        let _ = fs::remove_dir_all(&staging);
    }
    // A tarball downloaded with a browser passes its quarantine flag to every extracted file.
    #[cfg(target_os = "macos")]
    let _ = Command::new("xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&final_dir)
        .output();

    let tc = load_toolchain_from_root(&final_dir, "private_cache")?;

    let tmp_link = dest.join(format!(".current_tmp_{}", std::process::id()));
    if tmp_link.exists() {
        let _ = fs::remove_file(&tmp_link);
    }
    create_dir_symlink(&final_dir, &tmp_link)
        .context("failed to create toolchain current symlink")?;
    fs::rename(&tmp_link, &current_link).context("failed to update current symlink")?;

    // Each bundle is about 1 GB and nothing else removes it. Keep the one before this, because
    // open sessions still run it (see `bundle_root_in`). A repeated install of the same version
    // does not know which one that is, so it removes none.
    let installed = fs::canonicalize(&final_dir).ok();
    if previous != installed {
        for entry in fs::read_dir(&versions_dir).into_iter().flatten().flatten() {
            let path = fs::canonicalize(entry.path()).ok();
            if path != installed && path != previous {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }

    Ok(tc)
}

/// The Linux bundle is glibc-only, but this CLI is a static musl binary everywhere, so `cfg` cannot
/// tell: look for the glibc loader.
fn require_glibc(loader: &str, triple: &'static str) -> Result<&'static str> {
    if !Path::new(loader).exists() {
        bail!("`boiler run` needs glibc 2.34 or newer; musl-only systems such as Alpine are not supported yet (no {loader})");
    }
    // The prelude and worker in the bundle need GLIBC_2.34 symbols; older systems fail at run time.
    let found = Command::new("getconf").arg("GNU_LIBC_VERSION").output();
    if let Some(v) = found
        .ok()
        .and_then(|o| old_glibc(&String::from_utf8_lossy(&o.stdout)))
    {
        bail!("`boiler run` needs glibc 2.34 or newer; this system has glibc {v}");
    }
    Ok(triple)
}

/// `getconf GNU_LIBC_VERSION` output (`glibc 2.31`) -> the version, if it is older than 2.34.
fn old_glibc(getconf_out: &str) -> Option<String> {
    let ver = getconf_out.split_whitespace().nth(1)?;
    let (major, minor) = ver.split_once('.')?;
    let minor = minor.split('.').next()?;
    ((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?) < (2, 34)).then(|| ver.to_string())
}

pub fn host_toolchain_triple() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("linux", "x86_64") => require_glibc("/lib64/ld-linux-x86-64.so.2", "x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => require_glibc("/lib/ld-linux-aarch64.so.1", "aarch64-unknown-linux-gnu"),
        ("windows", _) => bail!(
            "Windows release archives bundle `boiler_prelude.dll` alongside `boiler.exe`; system `rustc` (msvc) is used automatically."
        ),
        (os, arch) => bail!("no prebuilt toolchain bundle for {os}/{arch}; install rustc via rustup"),
    }
}

pub fn select_toolchain_release_assets(
    release_json: &Value,
    triple: &str,
) -> Result<(String, Option<String>)> {
    let assets = release_json
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("GitHub Release JSON missing `assets` array"))?;
    let tar_suffix = format!("-{triple}.tar.gz");
    let sha_suffix = format!("-{triple}.tar.gz.sha256");

    let mut tar_url: Option<String> = None;
    let mut sha_url: Option<String> = None;
    for a in assets {
        let Some(name) = a.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(dl) = a.get("browser_download_url").and_then(|v| v.as_str()) else {
            continue;
        };
        if name.starts_with("boiler-toolchain-") && name.ends_with(&tar_suffix) {
            tar_url = Some(dl.to_string());
        } else if name.starts_with("boiler-toolchain-") && name.ends_with(&sha_suffix) {
            sha_url = Some(dl.to_string());
        }
    }
    let tar = tar_url
        .ok_or_else(|| anyhow!("no `boiler-toolchain-*{tar_suffix}` asset found in release"))?;
    Ok((tar, sha_url))
}

/// GitHub `owner/repo` releases come from: `BOILER_REPO`, else `BALOTIAS/boiler`.
pub fn release_repo() -> String {
    env::var("BOILER_REPO")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "BALOTIAS/boiler".to_string())
}

pub fn fetch_curl_text(url: &str, github_headers: bool) -> Result<String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL"]);
    if github_headers {
        cmd.args(["-H", "Accept: application/vnd.github+json"]);
        cmd.args(["-H", "User-Agent: boiler-cli"]);
        if let Ok(tok) = env::var("GITHUB_TOKEN").or_else(|_| env::var("GH_TOKEN")) {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                cmd.args(["-H", &format!("Authorization: Bearer {trimmed}")]);
            }
        }
    }
    cmd.arg(url);
    let out = cmd.output().context("failed to run curl")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("curl {url} failed: {}", stderr.trim());
    }
    String::from_utf8(out.stdout).context("non-UTF8 response from URL")
}

pub fn cmd_setup(args: &[String], cache_root: &Path) -> Result<()> {
    let mut status_only = false;
    let mut auto_fetch = false;
    let mut repo = release_repo();
    // The bundle must match this CLI (see `check_private_bundle`), so default to its own release.
    let mut version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let mut from_file: Option<PathBuf> = None;
    let mut url: Option<String> = None;
    let mut sha256: Option<String> = None;
    let mut dest: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--status" => status_only = true,
            "--auto" => auto_fetch = true,
            "--repo" => {
                i += 1;
                repo = args
                    .get(i)
                    .ok_or_else(|| anyhow!("missing owner/repo after --repo"))?
                    .clone();
            }
            "--version" => {
                i += 1;
                version = args
                    .get(i)
                    .ok_or_else(|| anyhow!("missing tag or `latest` after --version"))?
                    .clone();
            }
            "--from-file" => {
                i += 1;
                from_file = Some(PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| anyhow!("missing path after --from-file"))?,
                ));
            }
            "--url" => {
                i += 1;
                url = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow!("missing URL after --url"))?
                        .clone(),
                );
            }
            "--sha256" => {
                i += 1;
                sha256 = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow!("missing hex digest after --sha256"))?
                        .clone(),
                );
            }
            "--dest" => {
                i += 1;
                dest = Some(PathBuf::from(
                    args.get(i)
                        .ok_or_else(|| anyhow!("missing path after --dest"))?,
                ));
            }
            other => bail!("Unknown flag for `boiler setup`: {other}"),
        }
        i += 1;
    }

    if !auto_fetch && (status_only || (from_file.is_none() && url.is_none())) {
        let tc = resolve_toolchain(cache_root)?;
        println!("source: {}", tc.source);
        println!(
            "root_dir: {}",
            tc.root_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "<system>".to_string())
        );
        println!("rustc: {}", tc.rustc_bin.display());
        println!("prelude_dir: {}", tc.prelude_dir.display());
        println!("sysroot_lib_dir: {}", tc.sysroot_lib_dir.display());
        if let Some(v) = &tc.manifest_version {
            println!("manifest_version: {v}");
        }
        if let Some(l) = &tc.linker_bin {
            println!("linker_bin: {}", l.display());
        }
        if let Some(ml) = &tc.manifest_linker {
            println!("manifest_linker: {ml}");
        }
        if let Some(root) = private_toolchain_root().filter(|r| r.join("manifest.json").is_file()) {
            println!(
                "bundle_boiler_version: {} (this cli: {})",
                manifest_field(&root, "boiler_version").unwrap_or_else(|| "unknown".to_string()),
                env!("CARGO_PKG_VERSION")
            );
        }
        return Ok(());
    }

    let target_dest = match dest {
        Some(d) => d,
        None => default_setup_dest()?,
    };

    if let Some(path) = from_file {
        let tc = install_bundle_from_tarball(&path, sha256.as_deref(), &target_dest)?;
        println!(
            "installed private Boiler toolchain to {} (current -> {})",
            target_dest.display(),
            tc.root_dir.unwrap_or_default().display()
        );
        return Ok(());
    }

    if auto_fetch && url.is_none() && from_file.is_none() {
        let triple = host_toolchain_triple()?;
        let api_url = if version == "latest" {
            format!("https://api.github.com/repos/{repo}/releases/latest")
        } else {
            let tag = if version.starts_with('v') {
                version.clone()
            } else {
                format!("v{version}")
            };
            format!("https://api.github.com/repos/{repo}/releases/tags/{tag}")
        };
        let body = fetch_curl_text(&api_url, true)?;
        let rel_json: Value =
            serde_json::from_str(&body).with_context(|| format!("invalid JSON from {api_url}"))?;
        let (tar_url, sha_url_opt) = select_toolchain_release_assets(&rel_json, triple)?;
        // Never install unverified: no checksum is an error unless `--sha256` was given.
        if sha256.is_none() {
            let sha_url = sha_url_opt.ok_or_else(|| {
                anyhow!("release has no .sha256 for the toolchain bundle; pass --sha256 <hex>")
            })?;
            let raw_sha = fetch_curl_text(&sha_url, false)
                .context("could not fetch the toolchain bundle checksum")?;
            let first_tok = raw_sha
                .split_whitespace()
                .next()
                .filter(|t| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit()))
                .ok_or_else(|| anyhow!("no SHA-256 digest in {sha_url}"))?;
            sha256 = Some(first_tok.to_ascii_lowercase());
        }
        url = Some(tar_url);
    }

    if let Some(dl_url) = url {
        fs::create_dir_all(&target_dest)?;
        let tmp_tar = target_dest.join(format!(".download_{}.tar.gz", std::process::id()));
        let status = Command::new("curl")
            .arg("-fsSL")
            .arg("-o")
            .arg(&tmp_tar)
            .arg(&dl_url)
            .status()
            .context("failed to run curl")?;
        if !status.success() {
            let _ = fs::remove_file(&tmp_tar);
            bail!("failed to download toolchain bundle from {dl_url}");
        }
        let res = install_bundle_from_tarball(&tmp_tar, sha256.as_deref(), &target_dest);
        let _ = fs::remove_file(&tmp_tar);
        let tc = res?;
        println!(
            "installed private Boiler toolchain to {} (current -> {})",
            target_dest.display(),
            tc.root_dir.unwrap_or_default().display()
        );
        return Ok(());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_glibc_flags_only_versions_below_2_34() {
        assert_eq!(old_glibc("glibc 2.31\n").as_deref(), Some("2.31"));
        assert_eq!(old_glibc("glibc 2.9"), Some("2.9".into()));
        assert_eq!(old_glibc("glibc 2.34"), None);
        assert_eq!(old_glibc("glibc 2.39.1"), None);
        assert_eq!(old_glibc("glibc 3.0"), None);
        assert_eq!(old_glibc(""), None);
    }

    #[test]
    fn test_sha256_bytes() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_load_toolchain_rejects_missing_dir() {
        let missing = Path::new("/tmp/boiler_nonexistent_toolchain_dir_12345");
        assert!(load_toolchain_from_root(missing, "test").is_err());
    }

    /// A bundle layout without manifest.json; returns (root, libstd dir).
    fn fake_bundle(tag: &str) -> (PathBuf, PathBuf) {
        let root = env::temp_dir().join(format!("boiler_bundle_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let libstd = root.join(format!("lib/rustlib/{}-test/lib", env::consts::ARCH));
        fs::create_dir_all(&libstd).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("prelude")).unwrap();
        fs::write(libstd.join("libstd-1.so"), b"").unwrap();
        fs::write(libstd.join("std-1.dll"), b"").unwrap();
        fs::write(
            root.join(if cfg!(windows) {
                "bin/rustc.exe"
            } else {
                "bin/rustc"
            }),
            b"",
        )
        .unwrap();
        fs::write(root.join("prelude").join(PRELUDE_LIB_NAME), b"").unwrap();
        (root, libstd)
    }

    /// A fake bundle is usable only when its manifest names this CLI's version.
    #[test]
    fn test_check_private_bundle_version_gate() {
        let (root, libstd) = fake_bundle("gate");
        let err = check_private_bundle(&root).unwrap_err().to_string();
        assert!(
            err.contains("is for boiler unknown") && err.contains("boiler setup --auto"),
            "{err}"
        );

        fs::write(root.join("manifest.json"), r#"{"boiler_version": "0.0.1"}"#).unwrap();
        let err = check_private_bundle(&root).unwrap_err().to_string();
        assert!(err.contains("is for boiler 0.0.1, this is boiler"), "{err}");

        let manifest = serde_json::json!({"boiler_version": env!("CARGO_PKG_VERSION")});
        fs::write(root.join("manifest.json"), manifest.to_string()).unwrap();
        assert_eq!(check_private_bundle(&root).unwrap(), libstd);
        let _ = fs::remove_dir_all(&root);
    }

    /// A server that still runs after an update finds the bundle of its own version.
    #[cfg(unix)]
    #[test]
    fn test_update_keeps_the_previous_bundle_for_open_sessions() {
        let home = env::temp_dir().join(format!("boiler_home_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let (src, _) = fake_bundle("update");
        let cli = env!("CARGO_PKG_VERSION");
        // The same rustc in both releases, as it often is.
        let manifest = |v: &str| serde_json::json!({"boiler_version": v, "version": "1.0-x"});
        let install = |at: &Path, v: &str| {
            fs::create_dir_all(at).unwrap();
            fs::write(at.join("manifest.json"), manifest(v).to_string()).unwrap();
        };
        fs::write(src.join("manifest.json"), manifest(cli).to_string()).unwrap();
        let tarball = home.join("b.tar.gz");
        fs::create_dir_all(&home).unwrap();
        let ok = Command::new("tar")
            .args(["-czf"])
            .arg(&tarball)
            .arg("-C")
            .arg(&src)
            .arg(".")
            .status()
            .unwrap()
            .success();
        assert!(ok);

        // Two older bundles, `current` is the newer one (named as 0.2.4 named it).
        let versions = home.join("versions");
        install(&versions.join("older"), "0.0.1");
        install(&versions.join("1.0-x"), "0.0.2");
        create_dir_symlink(&versions.join("1.0-x"), &home.join("current")).unwrap();
        install_bundle_from_tarball(&tarball, None, &home).unwrap();
        let names = || {
            let mut n: Vec<String> = fs::read_dir(&versions)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            n.sort();
            n
        };
        let new = format!("{cli}-1.0-x");
        assert_eq!(names(), [new.clone(), "1.0-x".to_string()]);
        assert_eq!(bundle_root_in(&home), home.join("current"));
        // A second install of the same version keeps it too.
        install_bundle_from_tarball(&tarball, None, &home).unwrap();
        assert_eq!(names(), [new.clone(), "1.0-x".to_string()]);

        // Now this process is the old server: `current` is a newer release.
        install(&versions.join("99.0.0-1.0-x"), "99.0.0");
        fs::remove_file(home.join("current")).unwrap();
        create_dir_symlink(&versions.join("99.0.0-1.0-x"), &home.join("current")).unwrap();
        assert_eq!(bundle_root_in(&home), versions.join(&new));
        // A half-extracted bundle does not count.
        fs::rename(versions.join(&new), versions.join(".tmp_1")).unwrap();
        assert_eq!(bundle_root_in(&home), home.join("current"));
        let err = check_private_bundle(&home.join("current")).unwrap_err();
        let err = err.to_string();
        assert!(
            err.contains("boiler 99.0.0 is installed") && err.contains("Restart"),
            "{err}"
        );
        assert!(!err.contains("setup --auto"), "{err}");
        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&src);
    }

    /// The cc probe spawns a shell: a bundle with no fallback linker (every release) never runs it.
    #[test]
    fn test_bundle_without_fallback_linker_skips_cc_probe() {
        let (root, _) = fake_bundle("cc_probe");
        let manifest =
            serde_json::json!({"boiler_version": env!("CARGO_PKG_VERSION"), "linker": "system"});
        fs::write(root.join("manifest.json"), manifest.to_string()).unwrap();
        let probes = || CC_PROBES.with(|c| c.get());
        let before = probes();
        let tc = load_toolchain_from_root(&root, "test").unwrap();
        assert!(tc.linker_bin.is_none());
        assert_eq!(probes(), before, "no fallback linker, yet cc was probed");

        let lld = root.join("bin/rust-lld");
        fs::write(&lld, b"").unwrap();
        let tc = load_toolchain_from_root(&root, "test").unwrap();
        assert_eq!(probes(), before + 1, "a fallback linker needs the probe");
        assert_eq!(tc.linker_bin.is_some(), !system_cc_exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_rustc_version_number() {
        assert_eq!(
            rustc_version_number("rustc 1.100.1 (20ddd0171 2026-11-25)"),
            Some("1.100.1")
        );
        assert_eq!(rustc_version_number("rustc"), None);
        assert_eq!(rustc_version_number("garbage text"), None);
    }

    #[test]
    fn test_strip_windows_verbatim_str() {
        assert_eq!(
            strip_windows_verbatim_str(r"\\?\D:\a\boiler\target"),
            r"D:\a\boiler\target"
        );
        assert_eq!(
            strip_windows_verbatim_str(r"\\?\UNC\server\share\dir"),
            r"\\server\share\dir"
        );
        assert_eq!(
            strip_windows_verbatim_str("/usr/local/lib"),
            "/usr/local/lib"
        );
    }

    #[test]
    fn test_find_libstd_dir_prefers_host_arch() {
        let uniq = format!(
            "boiler_find_libstd_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(uniq);
        let wrong_lib = root.join("i686-pc-windows-msvc").join("lib");
        let host_triple = format!("{}-unknown-test", std::env::consts::ARCH);
        let host_lib = root.join(&host_triple).join("lib");
        fs::create_dir_all(&wrong_lib).unwrap();
        fs::create_dir_all(&host_lib).unwrap();
        fs::write(wrong_lib.join("libstd-1.so"), b"").unwrap();
        fs::write(host_lib.join("libstd-2.so"), b"").unwrap();

        let picked = find_libstd_dir(&root).unwrap();
        assert_eq!(picked, host_lib);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_select_toolchain_release_assets() {
        let rel = serde_json::json!({
            "assets": [
                {
                    "name": "boiler-aarch64-apple-darwin.tar.gz",
                    "browser_download_url": "https://example.com/cli.tar.gz"
                },
                {
                    "name": "boiler-toolchain-1.96.0-aarch64-apple-darwin.tar.gz",
                    "browser_download_url": "https://example.com/tc.tar.gz"
                },
                {
                    "name": "boiler-toolchain-1.96.0-aarch64-apple-darwin.tar.gz.sha256",
                    "browser_download_url": "https://example.com/tc.tar.gz.sha256"
                }
            ]
        });
        let (tar, sha) = select_toolchain_release_assets(&rel, "aarch64-apple-darwin").unwrap();
        assert_eq!(tar, "https://example.com/tc.tar.gz");
        assert_eq!(sha.as_deref(), Some("https://example.com/tc.tar.gz.sha256"));
        assert!(select_toolchain_release_assets(&rel, "riscv64-unknown-linux-gnu").is_err());
    }
}

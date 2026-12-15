use boiler_prelude::libc;
use std::collections::HashMap;
use std::ffi::CString;
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;

const MH_MAGIC_64: u32 = 0xfeed_facf;
const CPU_TYPE_ARM64: i32 = 0x0100_000c;
const MH_OBJECT: u32 = 1;
const LC_SYMTAB: u32 = 0x02;
const LC_SEGMENT_64: u32 = 0x19;

const N_TYPE_MASK: u8 = 0x0e;
const N_UNDF: u8 = 0x00;
const N_ABS: u8 = 0x02;
const N_SECT: u8 = 0x0e;
const N_EXT: u8 = 0x01;

const SECTION_TYPE_MASK: u32 = 0xff;
const S_ZEROFILL: u32 = 0x01;
const S_THREAD_LOCAL_VARIABLES: u32 = 0x13;
const S_ATTR_DEBUG: u32 = 0x0200_0000;

const ARM64_RELOC_UNSIGNED: u8 = 0;
const ARM64_RELOC_SUBTRACTOR: u8 = 1;
const ARM64_RELOC_BRANCH26: u8 = 2;
const ARM64_RELOC_PAGE21: u8 = 3;
const ARM64_RELOC_PAGEOFF12: u8 = 4;
const ARM64_RELOC_GOT_LOAD_PAGE21: u8 = 5;
const ARM64_RELOC_GOT_LOAD_PAGEOFF12: u8 = 6;
const ARM64_RELOC_POINTER_TO_GOT: u8 = 7;
const ARM64_RELOC_TLVP_LOAD_PAGE21: u8 = 8;
const ARM64_RELOC_TLVP_LOAD_PAGEOFF12: u8 = 9;
const ARM64_RELOC_ADDEND: u8 = 10;

const MAP_JIT: libc::c_int = 0x0800;
const RTLD_GLOBAL: libc::c_int = 0x8;
const RTLD_NOLOAD: libc::c_int = 0x10;
const RTLD_NOW: libc::c_int = 0x2;

extern "C" {
    fn pthread_jit_write_protect_np(enabled: libc::c_int);
    fn sys_icache_invalidate(start: *mut libc::c_void, len: usize);
}

#[derive(Debug)]
pub enum JitError {
    Unsupported(String),
    Io(String),
}

impl std::fmt::Display for JitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(s) => write!(f, "jit unsupported: {s}"),
            Self::Io(s) => write!(f, "jit io/parse error: {s}"),
        }
    }
}

pub type CdylibEntry = unsafe extern "C-unwind" fn() -> i32;

pub struct LoadedJit {
    base: *mut u8,
    len: usize,
    pub entry: CdylibEntry,
    /// FDEs registered with libunwind so panics can unwind through this code.
    fdes: Vec<usize>,
}

extern "C" {
    // Apple libunwind: registers / removes a single FDE.
    fn __register_frame(fde: *const u8);
    fn __deregister_frame(fde: *const u8);
}

/// Register every FDE in a relocated `__eh_frame` section with libunwind.
fn register_fdes(addr: usize, size: usize) -> Vec<usize> {
    let mut fdes = Vec::new();
    let mut off = 0usize;
    while off + 8 <= size {
        let p = addr + off;
        let len = unsafe { ptr::read_unaligned(p as *const u32) } as usize;
        // 0 terminates; 0xffffffff (64-bit DWARF) is not emitted for Mach-O objects.
        if len == 0 || len == 0xffff_ffff || off + 4 + len > size {
            break;
        }
        let cie_ptr = unsafe { ptr::read_unaligned((p + 4) as *const u32) };
        if cie_ptr != 0 {
            unsafe { __register_frame(p as *const u8) };
            fdes.push(p);
        }
        off += 4 + len;
    }
    fdes
}

impl Drop for LoadedJit {
    fn drop(&mut self) {
        for &fde in &self.fdes {
            unsafe { __deregister_frame(fde as *const u8) };
        }
        if !self.base.is_null() && self.len > 0 {
            unsafe {
                libc::munmap(self.base as *mut libc::c_void, self.len);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct RawSection {
    addr: u64,
    size: u64,
    offset: u32,
    align: u32,
    reloff: u32,
    nreloc: u32,
    flags: u32,
    load: bool,
}

#[derive(Clone, Copy)]
struct RawNlist {
    strx: u32,
    ntype: u8,
    nsect: u8,
    value: u64,
}

#[derive(Clone, Copy)]
struct RawReloc {
    address: i32,
    symbolnum: u32,
    pcrel: bool,
    length: u8,
    is_extern: bool,
    rtype: u8,
}

#[inline]
fn read_u32(buf: &[u8], off: usize) -> Result<u32, JitError> {
    let end = off
        .checked_add(4)
        .ok_or_else(|| JitError::Io("offset overflow".into()))?;
    let sl = buf
        .get(off..end)
        .ok_or_else(|| JitError::Io("unexpected EOF reading u32".into()))?;
    Ok(u32::from_le_bytes([sl[0], sl[1], sl[2], sl[3]]))
}

#[inline]
fn read_i32(buf: &[u8], off: usize) -> Result<i32, JitError> {
    Ok(read_u32(buf, off)? as i32)
}

#[inline]
fn read_u64(buf: &[u8], off: usize) -> Result<u64, JitError> {
    let end = off
        .checked_add(8)
        .ok_or_else(|| JitError::Io("offset overflow".into()))?;
    let sl = buf
        .get(off..end)
        .ok_or_else(|| JitError::Io("unexpected EOF reading u64".into()))?;
    Ok(u64::from_le_bytes([
        sl[0], sl[1], sl[2], sl[3], sl[4], sl[5], sl[6], sl[7],
    ]))
}

fn cstr_from_bytes(buf: &[u8], off: usize) -> &str {
    let slice = buf.get(off..).unwrap_or(&[]);
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    std::str::from_utf8(&slice[..end]).unwrap_or("")
}

fn fixed_name(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).unwrap_or("")
}

fn align_up(val: usize, align: usize) -> usize {
    if align <= 1 {
        val
    } else {
        (val + align - 1) & !(align - 1)
    }
}

struct SymbolHandles(Vec<usize>);

static PRELUDE_HANDLES: OnceLock<SymbolHandles> = OnceLock::new();

fn get_search_handles() -> &'static [usize] {
    &PRELUDE_HANDLES
        .get_or_init(|| {
            let mut handles = Vec::new();
            let mut candidates: Vec<String> = Vec::new();
            if let Ok(p) = std::env::var("BOILER_PRELUDE_LIB") {
                if !p.trim().is_empty() {
                    candidates.push(p);
                }
            }
            if let Ok(exe) = std::env::current_exe() {
                let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
                if let Some(dir) = exe.parent() {
                    candidates.push(
                        dir.join("libboiler_prelude.dylib")
                            .to_string_lossy()
                            .into_owned(),
                    );
                    if let Some(target) = dir.parent() {
                        candidates.push(
                            target
                                .join("prelude/release/libboiler_prelude.dylib")
                                .to_string_lossy()
                                .into_owned(),
                        );
                    }
                }
            }
            candidates.push("@rpath/libboiler_prelude.dylib".to_string());
            for cand in candidates {
                if let Ok(cs) = CString::new(cand.as_str()) {
                    let h =
                        unsafe { libc::dlopen(cs.as_ptr(), RTLD_NOW | RTLD_GLOBAL | RTLD_NOLOAD) };
                    if !h.is_null() {
                        let addr = h as usize;
                        if !handles.contains(&addr) {
                            handles.push(addr);
                        }
                    } else {
                        let h2 = unsafe { libc::dlopen(cs.as_ptr(), RTLD_NOW | RTLD_GLOBAL) };
                        if !h2.is_null() {
                            let addr = h2 as usize;
                            if !handles.contains(&addr) {
                                handles.push(addr);
                            }
                        }
                    }
                }
            }
            SymbolHandles(handles)
        })
        .0
}

/// Load the libraries of the packs a script uses. They stay local to their handles: two versions
/// of a pack have the same symbol names.
fn open_packs(packs: &[&str]) -> Result<Vec<usize>, JitError> {
    packs
        .iter()
        .map(|path| {
            let c_path = CString::new(*path).map_err(|e| JitError::Io(format!("{path}: {e}")))?;
            let h = unsafe { libc::dlopen(c_path.as_ptr(), RTLD_NOW | libc::RTLD_LOCAL) };
            if h.is_null() {
                return Err(JitError::Unsupported(format!("cannot load pack `{path}`")));
            }
            Ok(h as usize)
        })
        .collect()
}

fn dlsym_resolve(macho_sym_name: &str, packs: &[usize]) -> Option<usize> {
    let lookup_name = macho_sym_name.strip_prefix('_').unwrap_or(macho_sym_name);
    let c_name = CString::new(lookup_name).ok()?;
    for &h in packs {
        let p = unsafe { libc::dlsym(h as *mut libc::c_void, c_name.as_ptr()) };
        if !p.is_null() {
            return Some(p as usize);
        }
    }
    let ptr = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c_name.as_ptr()) };
    if !ptr.is_null() {
        return Some(ptr as usize);
    }
    for &raw_h in get_search_handles() {
        let p = unsafe { libc::dlsym(raw_h as *mut libc::c_void, c_name.as_ptr()) };
        if !p.is_null() {
            return Some(p as usize);
        }
    }
    None
}

fn is_skipped_section(segname: &str, sectname: &str, flags: u32) -> bool {
    if (flags & S_ATTR_DEBUG) != 0 {
        return true;
    }
    // `__eh_frame` is loaded and its FDEs registered so panics can unwind through JIT frames.
    sectname == "__compact_unwind"
        || sectname.starts_with("__debug")
        || sectname.starts_with("__apple_")
        || sectname.starts_with("__llvm_")
        || segname == "__DWARF"
}

pub fn load_object(obj_path: &Path, packs: &[&str]) -> Result<LoadedJit, JitError> {
    let data = std::fs::read(obj_path)
        .map_err(|e| JitError::Io(format!("read {}: {e}", obj_path.display())))?;
    load_object_bytes(&data, &open_packs(packs)?)
}

pub fn load_object_bytes(data: &[u8], packs: &[usize]) -> Result<LoadedJit, JitError> {
    if data.len() < 32 {
        return Err(JitError::Io("object too small for Mach-O header".into()));
    }
    let magic = read_u32(data, 0)?;
    let cputype = read_i32(data, 4)?;
    let filetype = read_u32(data, 12)?;
    let ncmds = read_u32(data, 16)? as usize;
    let sizeofcmds = read_u32(data, 20)? as usize;
    if magic != MH_MAGIC_64 || cputype != CPU_TYPE_ARM64 || filetype != MH_OBJECT {
        return Err(JitError::Unsupported(format!(
            "unexpected Mach-O header magic=0x{magic:x} cpu=0x{cputype:x} type={filetype}"
        )));
    }
    if 32 + sizeofcmds > data.len() {
        return Err(JitError::Io("load commands extend past EOF".into()));
    }

    let mut sections: Vec<RawSection> = Vec::new();
    let mut eh_frame_idx: Option<usize> = None;
    let mut symoff: usize = 0;
    let mut nsyms: usize = 0;
    let mut stroff: usize = 0;
    let mut strsize: usize = 0;
    let mut seen_symtab = false;

    let mut cmd_off = 32usize;
    for _ in 0..ncmds {
        let cmd = read_u32(data, cmd_off)?;
        let cmdsize = read_u32(data, cmd_off + 4)? as usize;
        if cmdsize < 8 || cmd_off + cmdsize > 32 + sizeofcmds {
            return Err(JitError::Io("invalid load command size".into()));
        }
        if cmd == LC_SEGMENT_64 {
            if cmdsize < 72 {
                return Err(JitError::Io("truncated LC_SEGMENT_64".into()));
            }
            let nsects = read_u32(data, cmd_off + 64)? as usize;
            let mut sec_off = cmd_off + 72;
            for _ in 0..nsects {
                if sec_off + 80 > cmd_off + cmdsize {
                    return Err(JitError::Io("truncated section_64".into()));
                }
                let sectname = fixed_name(&data[sec_off..sec_off + 16]);
                let segname = fixed_name(&data[sec_off + 16..sec_off + 32]);
                let addr = read_u64(data, sec_off + 32)?;
                let size = read_u64(data, sec_off + 40)?;
                let offset = read_u32(data, sec_off + 48)?;
                let align = read_u32(data, sec_off + 52)?;
                let reloff = read_u32(data, sec_off + 56)?;
                let nreloc = read_u32(data, sec_off + 60)?;
                let flags = read_u32(data, sec_off + 64)?;

                let skip = is_skipped_section(segname, sectname, flags);
                if !skip && (flags & SECTION_TYPE_MASK) == S_THREAD_LOCAL_VARIABLES {
                    return Err(JitError::Unsupported(format!(
                        "internal TLV section {segname},{sectname}"
                    )));
                }
                if sectname == "__eh_frame" {
                    eh_frame_idx = Some(sections.len());
                }
                sections.push(RawSection {
                    addr,
                    size,
                    offset,
                    align,
                    reloff,
                    nreloc,
                    flags,
                    load: !skip,
                });
                sec_off += 80;
            }
        } else if cmd == LC_SYMTAB {
            if cmdsize < 24 {
                return Err(JitError::Io("truncated LC_SYMTAB".into()));
            }
            symoff = read_u32(data, cmd_off + 8)? as usize;
            nsyms = read_u32(data, cmd_off + 12)? as usize;
            stroff = read_u32(data, cmd_off + 16)? as usize;
            strsize = read_u32(data, cmd_off + 20)? as usize;
            seen_symtab = true;
        }
        cmd_off += cmdsize;
    }

    if !seen_symtab || stroff + strsize > data.len() || symoff + nsyms * 16 > data.len() {
        return Err(JitError::Io("missing or out-of-bounds LC_SYMTAB".into()));
    }
    let strtab = &data[stroff..stroff + strsize];

    let mut symbols: Vec<RawNlist> = Vec::with_capacity(nsyms);
    for i in 0..nsyms {
        let off = symoff + i * 16;
        let strx = read_u32(data, off)?;
        let ntype = data[off + 4];
        let nsect = data[off + 5];
        let value = read_u64(data, off + 8)?;
        symbols.push(RawNlist {
            strx,
            ntype,
            nsect,
            value,
        });
    }

    // Read relocations per loaded section and validate reloc types + collect GOT / common needs
    let mut sec_relocs: Vec<Vec<RawReloc>> = vec![Vec::new(); sections.len()];
    let mut got_syms: Vec<usize> = Vec::new();
    let mut got_index_by_sym: HashMap<usize, usize> = HashMap::new();
    let mut ext_addrs: HashMap<usize, usize> = HashMap::new();
    let mut common_allocs: Vec<(usize, usize)> = Vec::new(); // (sym_idx, size)

    for (s_idx, sec) in sections.iter().enumerate() {
        if !sec.load || sec.nreloc == 0 {
            continue;
        }
        let roff = sec.reloff as usize;
        let rc = sec.nreloc as usize;
        if roff + rc * 8 > data.len() {
            return Err(JitError::Io("relocations out of bounds".into()));
        }
        let mut list = Vec::with_capacity(rc);
        for k in 0..rc {
            let entry_off = roff + k * 8;
            let address = read_i32(data, entry_off)?;
            let word = read_u32(data, entry_off + 4)?;
            let symbolnum = word & 0x00ff_ffff;
            let pcrel = ((word >> 24) & 1) != 0;
            let length = ((word >> 25) & 3) as u8;
            let is_extern = ((word >> 27) & 1) != 0;
            let rtype = ((word >> 28) & 0xf) as u8;

            match rtype {
                ARM64_RELOC_UNSIGNED
                | ARM64_RELOC_SUBTRACTOR
                | ARM64_RELOC_BRANCH26
                | ARM64_RELOC_PAGE21
                | ARM64_RELOC_PAGEOFF12
                | ARM64_RELOC_GOT_LOAD_PAGE21
                | ARM64_RELOC_GOT_LOAD_PAGEOFF12
                | ARM64_RELOC_POINTER_TO_GOT
                | ARM64_RELOC_TLVP_LOAD_PAGE21
                | ARM64_RELOC_TLVP_LOAD_PAGEOFF12
                | ARM64_RELOC_ADDEND => {}
                other => {
                    return Err(JitError::Unsupported(format!(
                        "unsupported arm64 reloc type {other}"
                    )));
                }
            }

            if rtype != ARM64_RELOC_ADDEND && is_extern {
                let sym_idx = symbolnum as usize;
                let sym = symbols
                    .get(sym_idx)
                    .ok_or_else(|| JitError::Io("reloc symbol index out of range".into()))?;
                let ty = sym.ntype & N_TYPE_MASK;
                if ty == N_UNDF && !ext_addrs.contains_key(&sym_idx) {
                    let name = cstr_from_bytes(strtab, sym.strx as usize);
                    if let Some(addr) = dlsym_resolve(name, packs) {
                        ext_addrs.insert(sym_idx, addr);
                    } else if (sym.ntype & N_EXT) != 0 && sym.nsect == 0 && sym.value > 0 {
                        common_allocs.push((sym_idx, sym.value as usize));
                        ext_addrs.insert(sym_idx, 0);
                    } else {
                        return Err(JitError::Unsupported(format!(
                            "unresolved external symbol `{name}`"
                        )));
                    }
                }
                if matches!(
                    rtype,
                    ARM64_RELOC_GOT_LOAD_PAGE21
                        | ARM64_RELOC_GOT_LOAD_PAGEOFF12
                        | ARM64_RELOC_POINTER_TO_GOT
                        | ARM64_RELOC_TLVP_LOAD_PAGE21
                        | ARM64_RELOC_TLVP_LOAD_PAGEOFF12
                ) {
                    got_index_by_sym.entry(sym_idx).or_insert_with(|| {
                        let slot = got_syms.len();
                        got_syms.push(sym_idx);
                        slot
                    });
                }
            }

            list.push(RawReloc {
                address,
                symbolnum,
                pcrel,
                length,
                is_extern,
                rtype,
            });
        }
        sec_relocs[s_idx] = list;
    }

    // Count external/potentially far BRANCH26 targets for veneer stubs
    let mut veneer_count = 0usize;
    for list in &sec_relocs {
        for r in list {
            if r.rtype == ARM64_RELOC_BRANCH26 && r.is_extern {
                veneer_count += 1;
            }
        }
    }

    // Compute slab layout: sections + common symbols + GOT + branch veneers
    let mut cursor = 0usize;
    let mut sec_offsets = vec![0usize; sections.len()];
    for (idx, sec) in sections.iter().enumerate() {
        if !sec.load {
            continue;
        }
        let align_bytes = 1usize << sec.align.min(14);
        cursor = align_up(cursor, align_bytes.max(16));
        sec_offsets[idx] = cursor;
        cursor += (sec.size as usize).max(1);
    }

    let mut common_offsets: HashMap<usize, usize> = HashMap::new();
    for &(sym_idx, sz) in &common_allocs {
        cursor = align_up(cursor, 16);
        common_offsets.insert(sym_idx, cursor);
        cursor += sz.max(1);
    }

    cursor = align_up(cursor, 16);
    let got_offset = cursor;
    cursor += got_syms.len() * 8;

    cursor = align_up(cursor, 16);
    let veneer_offset = cursor;
    cursor += veneer_count * 16;

    let slab_len = align_up(cursor.max(16384), 16384);
    let base = unsafe {
        libc::mmap(
            ptr::null_mut(),
            slab_len,
            libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
            libc::MAP_PRIVATE | libc::MAP_ANON | MAP_JIT,
            -1,
            0,
        )
    };
    if base == libc::MAP_FAILED {
        return Err(JitError::Unsupported("mmap(MAP_JIT) failed".into()));
    }
    let base_ptr = base as *mut u8;
    let base_addr = base_ptr as usize;

    // Populate slab under write-unprotect guard
    struct JitWriteGuard;
    impl Drop for JitWriteGuard {
        fn drop(&mut self) {
            unsafe {
                pthread_jit_write_protect_np(1);
            }
        }
    }

    let res = (|| -> Result<(CdylibEntry, Option<(usize, usize)>), JitError> {
        unsafe {
            pthread_jit_write_protect_np(0);
        }
        let _wguard = JitWriteGuard;

        // Zero entire slab cleanly so ZEROFILL & common sections start at 0
        unsafe {
            ptr::write_bytes(base_ptr, 0, slab_len);
        }

        // Copy raw initialized section bytes
        let mut sec_loaded_addrs = vec![0usize; sections.len()];
        for (idx, sec) in sections.iter().enumerate() {
            if !sec.load {
                continue;
            }
            let dst_addr = base_addr + sec_offsets[idx];
            sec_loaded_addrs[idx] = dst_addr;
            let stype = sec.flags & SECTION_TYPE_MASK;
            if stype != S_ZEROFILL && sec.size > 0 {
                let start = sec.offset as usize;
                let end = start + sec.size as usize;
                let src = data
                    .get(start..end)
                    .ok_or_else(|| JitError::Io("section bytes out of bounds".into()))?;
                unsafe {
                    ptr::copy_nonoverlapping(src.as_ptr(), dst_addr as *mut u8, src.len());
                }
            }
        }

        // Build final resolved symbol addresses
        let mut sym_addrs = vec![0usize; symbols.len()];
        let mut entry_fn_addr: Option<usize> = None;
        for (idx, sym) in symbols.iter().enumerate() {
            let ty = sym.ntype & N_TYPE_MASK;
            let addr = if let Some(&common_off) = common_offsets.get(&idx) {
                base_addr + common_off
            } else if let Some(&ext) = ext_addrs.get(&idx) {
                ext
            } else if ty == N_SECT && sym.nsect > 0 {
                let s_idx = (sym.nsect - 1) as usize;
                let sec = sections
                    .get(s_idx)
                    .ok_or_else(|| JitError::Io("symbol n_sect out of range".into()))?;
                if !sec.load {
                    0
                } else {
                    sec_loaded_addrs[s_idx] + (sym.value - sec.addr) as usize
                }
            } else if ty == N_ABS {
                sym.value as usize
            } else {
                0
            };
            sym_addrs[idx] = addr;
            let name = cstr_from_bytes(strtab, sym.strx as usize);
            if (sym.ntype & N_EXT) != 0
                && addr != 0
                && (name == "_boiler_cdylib_entry" || name == "boiler_cdylib_entry")
            {
                entry_fn_addr = Some(addr);
            }
        }

        let entry_addr = entry_fn_addr.ok_or_else(|| {
            JitError::Unsupported("object missing _boiler_cdylib_entry symbol".into())
        })?;

        // Populate GOT slots
        for (slot, &sym_idx) in got_syms.iter().enumerate() {
            let slot_addr = base_addr + got_offset + slot * 8;
            let sym_val = sym_addrs[sym_idx] as u64;
            unsafe {
                ptr::write_unaligned(slot_addr as *mut u64, sym_val);
            }
        }

        // Apply relocations per loaded section
        let mut veneer_next = base_addr + veneer_offset;
        let mut veneer_by_target: HashMap<usize, usize> = HashMap::new();

        for (s_idx, relocs) in sec_relocs.iter().enumerate() {
            if !sections[s_idx].load || relocs.is_empty() {
                continue;
            }
            let sec_base = sec_loaded_addrs[s_idx];
            let sec_raw_addr = sections[s_idx].addr;
            let mut k = 0usize;
            let mut pending_addend: i64 = 0;

            while k < relocs.len() {
                let r = relocs[k];
                k += 1;

                if r.rtype == ARM64_RELOC_ADDEND {
                    // Signed 24-bit addend in r_symbolnum
                    let raw = r.symbolnum & 0x00ff_ffff;
                    pending_addend = (((raw << 8) as i32) >> 8) as i64;
                    continue;
                }

                let addend = pending_addend;
                pending_addend = 0;

                if r.address < 0 || (r.address as u64) >= sections[s_idx].size {
                    return Err(JitError::Io("relocation address outside section".into()));
                }
                let place = sec_base + r.address as usize;

                if r.rtype == ARM64_RELOC_SUBTRACTOR {
                    let next = relocs
                        .get(k)
                        .ok_or_else(|| JitError::Io("dangling ARM64_RELOC_SUBTRACTOR".into()))?;
                    k += 1;
                    if next.rtype != ARM64_RELOC_UNSIGNED || next.address != r.address {
                        return Err(JitError::Unsupported(
                            "SUBTRACTOR not paired with UNSIGNED at same address".into(),
                        ));
                    }
                    let sub_target = if r.is_extern {
                        sym_addrs[r.symbolnum as usize] as i64
                    } else {
                        let sub_s_idx = (r.symbolnum as usize).checked_sub(1).ok_or_else(|| {
                            JitError::Io("invalid SUBTRACTOR section ordinal 0".into())
                        })?;
                        sec_loaded_addrs[sub_s_idx] as i64
                    };
                    let add_target = if next.is_extern {
                        sym_addrs[next.symbolnum as usize] as i64
                    } else {
                        let add_s_idx =
                            (next.symbolnum as usize).checked_sub(1).ok_or_else(|| {
                                JitError::Io("invalid UNSIGNED section ordinal 0".into())
                            })?;
                        sec_loaded_addrs[add_s_idx] as i64
                    };
                    match next.length {
                        2 => {
                            let cur = unsafe { ptr::read_unaligned(place as *const i32) } as i64;
                            let val = (add_target - sub_target + cur) as i32;
                            unsafe { ptr::write_unaligned(place as *mut i32, val) };
                        }
                        3 => {
                            let cur = unsafe { ptr::read_unaligned(place as *const i64) };
                            let val = add_target - sub_target + cur;
                            unsafe { ptr::write_unaligned(place as *mut i64, val) };
                        }
                        other => {
                            return Err(JitError::Unsupported(format!(
                                "unsupported SUBTRACTOR length {other}"
                            )));
                        }
                    }
                    let _ = sec_raw_addr;
                    continue;
                }

                let resolve_target = |rel: &RawReloc,
                                      cur_in_sec: Option<i64>|
                 -> Result<usize, JitError> {
                    if rel.is_extern {
                        let a = sym_addrs[rel.symbolnum as usize];
                        if a == 0 {
                            return Err(JitError::Unsupported(
                                "null external symbol address".into(),
                            ));
                        }
                        Ok(a)
                    } else {
                        let ts_idx = (rel.symbolnum as usize).saturating_sub(1);
                        let ts = sections.get(ts_idx).ok_or_else(|| {
                            JitError::Io("internal reloc section out of bounds".into())
                        })?;
                        if !ts.load {
                            return Err(JitError::Unsupported("reloc to skipped section".into()));
                        }
                        let loaded = sec_loaded_addrs[ts_idx];
                        if let Some(raw_ptr) = cur_in_sec {
                            // Internal pointer stores VM addr in the object file (ts.addr + offset)
                            Ok((loaded as i64 + (raw_ptr - ts.addr as i64)) as usize)
                        } else {
                            Ok(loaded)
                        }
                    }
                };

                match r.rtype {
                    ARM64_RELOC_UNSIGNED => match r.length {
                        3 => {
                            let cur = unsafe { ptr::read_unaligned(place as *const i64) };
                            let val = if r.is_extern {
                                let tgt = resolve_target(&r, None)?;
                                (tgt as i64).wrapping_add(cur)
                            } else {
                                resolve_target(&r, Some(cur))? as i64
                            };
                            let val = if r.pcrel { val - place as i64 } else { val };
                            unsafe { ptr::write_unaligned(place as *mut i64, val) };
                        }
                        2 => {
                            let cur = unsafe { ptr::read_unaligned(place as *const i32) } as i64;
                            let val = if r.is_extern {
                                let tgt = resolve_target(&r, None)?;
                                (tgt as i64).wrapping_add(cur)
                            } else {
                                resolve_target(&r, Some(cur))? as i64
                            };
                            let val = if r.pcrel { val - place as i64 } else { val };
                            unsafe { ptr::write_unaligned(place as *mut i32, val as i32) };
                        }
                        other => {
                            return Err(JitError::Unsupported(format!(
                                "unsupported UNSIGNED length {other}"
                            )));
                        }
                    },
                    ARM64_RELOC_BRANCH26 => {
                        let target =
                            (resolve_target(&r, None)? as i64).wrapping_add(addend) as usize;
                        let delta = (target as isize) - (place as isize);
                        let dest = if (-134_217_728..134_217_728).contains(&delta) {
                            target
                        } else if let Some(&v) = veneer_by_target.get(&target) {
                            v
                        } else {
                            let stub = veneer_next;
                            veneer_next += 16;
                            // ldr x16, #8 (0x58000050); br x16 (0xd61f0200); .quad target
                            unsafe {
                                ptr::write_unaligned(stub as *mut u32, 0x5800_0050);
                                ptr::write_unaligned((stub + 4) as *mut u32, 0xd61f_0200);
                                ptr::write_unaligned((stub + 8) as *mut u64, target as u64);
                            }
                            veneer_by_target.insert(target, stub);
                            stub
                        };
                        let disp = (dest as isize) - (place as isize);
                        if !(-134_217_728..134_217_728).contains(&disp) {
                            return Err(JitError::Unsupported(
                                "BRANCH26 veneer out of range".into(),
                            ));
                        }
                        let insn = unsafe { ptr::read_unaligned(place as *const u32) };
                        let imm26 = ((disp >> 2) as u32) & 0x03ff_ffff;
                        unsafe {
                            ptr::write_unaligned(place as *mut u32, (insn & 0xfc00_0000) | imm26);
                        }
                    }
                    ARM64_RELOC_PAGE21
                    | ARM64_RELOC_GOT_LOAD_PAGE21
                    | ARM64_RELOC_TLVP_LOAD_PAGE21 => {
                        let target_addr = if r.rtype == ARM64_RELOC_PAGE21 {
                            (resolve_target(&r, None)? as i64).wrapping_add(addend)
                        } else {
                            let sym_idx = r.symbolnum as usize;
                            let slot = got_index_by_sym[&sym_idx];
                            (base_addr + got_offset + slot * 8) as i64
                        };
                        let target_page = target_addr & !0xfff_i64;
                        let place_page = (place as i64) & !0xfff_i64;
                        let page_delta = (target_page - place_page) >> 12;
                        if !(-1_048_576..=1_048_575).contains(&page_delta) {
                            return Err(JitError::Unsupported(format!(
                                "ADRP page delta {page_delta} out of +/-4GiB range"
                            )));
                        }
                        let imm = (page_delta as u64) & 0x1f_ffff;
                        let immlo = ((imm & 0x3) as u32) << 29;
                        let immhi = (((imm >> 2) & 0x7_ffff) as u32) << 5;
                        let insn = unsafe { ptr::read_unaligned(place as *const u32) };
                        unsafe {
                            ptr::write_unaligned(
                                place as *mut u32,
                                (insn & 0x9f00_001f) | immlo | immhi,
                            );
                        }
                    }
                    ARM64_RELOC_PAGEOFF12
                    | ARM64_RELOC_GOT_LOAD_PAGEOFF12
                    | ARM64_RELOC_TLVP_LOAD_PAGEOFF12 => {
                        let target_addr = if r.rtype == ARM64_RELOC_PAGEOFF12 {
                            (resolve_target(&r, None)? as i64).wrapping_add(addend) as usize
                        } else {
                            let sym_idx = r.symbolnum as usize;
                            let slot = got_index_by_sym[&sym_idx];
                            base_addr + got_offset + slot * 8
                        };
                        let insn = unsafe { ptr::read_unaligned(place as *const u32) };
                        let shift: u32 = if (insn & 0x7f80_0000) == 0x1100_0000 {
                            // ADD (immediate) 32-bit or 64-bit
                            0
                        } else if (insn & 0x3b00_0000) == 0x3900_0000 {
                            // LDR / STR unsigned immediate
                            let size = (insn >> 30) & 3;
                            let is_simd = ((insn >> 26) & 1) == 1;
                            let opc = (insn >> 22) & 3;
                            if is_simd && size == 0 && (opc & 2) == 2 {
                                4
                            } else {
                                size
                            }
                        } else {
                            return Err(JitError::Unsupported(format!(
                                "unrecognized PAGEOFF12 insn 0x{insn:08x}"
                            )));
                        };
                        let page_off = ((target_addr & 0xfff) >> shift) as u32;
                        let patched = (insn & 0xffc0_03ff) | ((page_off & 0xfff) << 10);
                        unsafe { ptr::write_unaligned(place as *mut u32, patched) };
                    }
                    ARM64_RELOC_POINTER_TO_GOT => {
                        let sym_idx = r.symbolnum as usize;
                        let slot = got_index_by_sym[&sym_idx];
                        let slot_addr = (base_addr + got_offset + slot * 8) as i64;
                        match (r.pcrel, r.length) {
                            (true, 2) => {
                                let rel = (slot_addr - place as i64) as i32;
                                unsafe { ptr::write_unaligned(place as *mut i32, rel) };
                            }
                            (false, 3) => {
                                unsafe {
                                    ptr::write_unaligned(place as *mut u64, slot_addr as u64)
                                };
                            }
                            _ => {
                                return Err(JitError::Unsupported(
                                    "unsupported POINTER_TO_GOT encoding".into(),
                                ));
                            }
                        }
                    }
                    _ => {
                        return Err(JitError::Unsupported(format!(
                            "unhandled reloc type {}",
                            r.rtype
                        )));
                    }
                }
            }
        }

        unsafe {
            sys_icache_invalidate(base_ptr as *mut libc::c_void, slab_len);
        }
        let entry: CdylibEntry = unsafe { std::mem::transmute(entry_addr) };
        let eh_frame = eh_frame_idx.map(|i| (sec_loaded_addrs[i], sections[i].size as usize));
        Ok((entry, eh_frame))
    })();

    match res {
        Ok((entry, eh_frame)) => Ok(LoadedJit {
            base: base_ptr,
            len: slab_len,
            entry,
            fdes: eh_frame
                .map(|(addr, size)| register_fdes(addr, size))
                .unwrap_or_default(),
        }),
        Err(e) => {
            unsafe {
                libc::munmap(base, slab_len);
            }
            Err(e)
        }
    }
}

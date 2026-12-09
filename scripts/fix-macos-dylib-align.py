#!/usr/bin/env python3
"""Ensure Mach-O 64-bit LC_SYMTAB.stroff is 8-byte aligned on macOS ld_prime dylibs."""
import os
import struct
import subprocess
import sys

MH_MAGIC_64 = 0xFEEDFACF
LC_SYMTAB = 0x2
LC_SEGMENT_64 = 0x19
PAGE_SIZE = 0x4000


def parse_macho_64(buf: bytearray):
    magic, _, _, _, ncmds = struct.unpack_from("<IIIII", buf, 0)
    if magic != MH_MAGIC_64:
        raise RuntimeError(f"unsupported Mach-O magic: 0x{magic:08x}")

    symtab_off = None
    linkedit_off = None
    off = 32
    for _ in range(ncmds):
        cmd, cmdsize = struct.unpack_from("<II", buf, off)
        if cmd == LC_SYMTAB:
            symtab_off = off
        elif cmd == LC_SEGMENT_64:
            segname = buf[off + 8 : off + 24].split(b"\x00", 1)[0]
            if segname == b"__LINKEDIT":
                linkedit_off = off
        off += cmdsize

    if symtab_off is None or linkedit_off is None:
        raise RuntimeError("missing LC_SYMTAB or __LINKEDIT segment")
    return symtab_off, linkedit_off


def fix_dylib(path: str) -> None:
    if not os.path.isfile(path):
        return

    data = bytearray(open(path, "rb").read())
    symtab_off, _ = parse_macho_64(data)
    _, _, stroff, _ = struct.unpack_from("<IIII", data, symtab_off + 8)

    if stroff % 8 == 0:
        print(f"aligned (ok): {path} (stroff=0x{stroff:x})")
        return

    pad = (8 - (stroff % 8)) % 8
    subprocess.run(["codesign", "--remove-signature", path], check=True)

    data = bytearray(open(path, "rb").read())
    symtab_off, linkedit_off = parse_macho_64(data)
    symoff, _, stroff, strsize = struct.unpack_from("<IIII", data, symtab_off + 8)
    _, vmsize, fileoff, filesize = struct.unpack_from("<QQQQ", data, linkedit_off + 24)

    if symoff >= stroff:
        raise RuntimeError(f"unexpected layout in {path}: symoff={symoff} >= stroff={stroff}")
    if stroff % 8 == 0:
        subprocess.run(["codesign", "--force", "--sign", "-", path], check=True)
        return

    patched = bytearray()
    patched.extend(data[:stroff])
    patched.extend(b"\x00" * pad)
    patched.extend(data[stroff:])

    new_stroff = stroff + pad
    new_filesize = max(filesize + pad, (new_stroff + strsize) - fileoff)
    new_vmsize = vmsize
    if new_filesize > new_vmsize:
        new_vmsize = ((new_filesize + PAGE_SIZE - 1) // PAGE_SIZE) * PAGE_SIZE

    struct.pack_into("<I", patched, symtab_off + 16, new_stroff)
    struct.pack_into("<Q", patched, linkedit_off + 32, new_vmsize)
    struct.pack_into("<Q", patched, linkedit_off + 48, new_filesize)

    with open(path, "wb") as f:
        f.write(patched)

    subprocess.run(["codesign", "--force", "--sign", "-", path], check=True)
    print(f"aligned (+{pad}B): {path} (stroff=0x{new_stroff:x})")


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: fix-macos-dylib-align.py <dylib> [...]", file=sys.stderr)
        return 1
    for p in sys.argv[1:]:
        fix_dylib(p)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

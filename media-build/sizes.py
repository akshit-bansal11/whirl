"""Bytes of whirl-media.exe per library, from the linker map."""
import collections, lzma, re, sys

sizes = collections.Counter()
section = None
started = False
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
    if line.startswith("Linker script and memory map"):
        started = True
    if not started:
        continue
    head = re.match(r"^ ?(\.[\w$.]+)", line)
    if head:
        section = head.group(1)
    hit = re.search(r"\s0x[0-9a-f]+\s+0x([0-9a-f]+)\s+(\S+\.(?:a\(\S+\)|o))\s*$", line)
    if not hit or not section or section.startswith((".bss", ".debug")):
        continue
    lib = hit.group(2).split("(")[0].replace("\\", "/").split("/")[-1]
    sizes["ffmpeg program" if lib.endswith(".o") else lib] += int(hit.group(1), 16)

exe = open(sys.argv[2], "rb").read()
packed = len(lzma.compress(exe, preset=9 | lzma.PRESET_EXTREME))
print(f"{sys.argv[2].rsplit('/', 1)[-1]}:{len(exe)} bytes, {packed} bytes with LZMA")
for lib, size in sizes.most_common():
    print(f"{size:>10}  {lib}")

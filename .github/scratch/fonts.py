# What the Windows fonts on this machine can draw, and how they sit in a row.
import glob, os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
def head(d, i=0):
    base = 0
    if d[:4] == b'ttcf': base = struct.unpack('>I', d[12+4*i:16+4*i])[0]
    n = struct.unpack('>H', d[base+4:base+6])[0]; t = {}
    for k in range(n):
        tag, _, off, ln = struct.unpack('>4sIII', d[base+12+16*k:base+28+16*k]); t[tag] = (off, ln)
    return t
def cmap(d, t):
    o = t[b'cmap'][0]; cnt = struct.unpack('>H', d[o+2:o+4])[0]; out = set()
    for i in range(cnt):
        p, e, off = struct.unpack('>HHI', d[o+4+8*i:o+12+8*i]); s = o+off; f = struct.unpack('>H', d[s:s+2])[0]
        if f == 4:
            sc = struct.unpack('>H', d[s+6:s+8])[0]//2
            ends = struct.unpack(f'>{sc}H', d[s+14:s+14+2*sc]); starts = struct.unpack(f'>{sc}H', d[s+16+2*sc:s+16+4*sc])
            deltas = struct.unpack(f'>{sc}h', d[s+16+4*sc:s+16+6*sc]); ro = s+16+6*sc; offs = struct.unpack(f'>{sc}H', d[ro:ro+2*sc])
            for k in range(sc):
                for c in range(starts[k], min(ends[k], 0xFFFE)+1):
                    if offs[k] == 0: g = (c+deltas[k]) & 0xFFFF
                    else:
                        a = ro+2*k+offs[k]+2*(c-starts[k]); g = struct.unpack('>H', d[a:a+2])[0]
                        if g: g = (g+deltas[k]) & 0xFFFF
                    if g: out.add(c)
        elif f == 12:
            for k in range(struct.unpack('>I', d[s+12:s+16])[0]):
                a, b, g = struct.unpack('>III', d[s+16+12*k:s+28+12*k]); out.update(range(a, b+1))
    return out
kana = [*range(0x3041, 0x3097), *range(0x30A1, 0x30FB)]
kanji = []
for hi in range(0x88, 0xA0):          # JIS level 1 and a part of level 2, by their Shift_JIS codes
    for lo in range(0x40, 0xFD):
        try: c = bytes([hi, lo]).decode('cp932')
        except UnicodeDecodeError: continue
        if len(c) == 1: kanji.append(ord(c))
folder = os.path.join(os.environ['WINDIR'], 'Fonts')
for name in ('YuGothM.ttc', 'YuGothR.ttc', 'YuGothB.ttc', 'meiryo.ttc', 'msgothic.ttc', 'msyh.ttc', 'msjh.ttc', 'malgun.ttf', 'simsun.ttc', 'segoeui.ttf', 'seguisym.ttf', 'seguiemj.ttf', 'LeelawUI.ttf', 'Nirmala.ttf', 'Nirmala.ttc'):
    p = os.path.join(folder, name)
    if not os.path.exists(p): print(f'FONT {name}: not here'); continue
    d = open(p, 'rb').read(); t = head(d); em = struct.unpack('>H', d[t[b'head'][0]+18:t[b'head'][0]+20])[0]
    a, de, g = struct.unpack('>hhh', d[t[b'hhea'][0]+4:t[b'hhea'][0]+10]); o = t[b'OS/2'][0]
    fs = struct.unpack('>H', d[o+62:o+64])[0]; w = struct.unpack('>H', d[o+4:o+6])[0]; ta, td, tg = struct.unpack('>hhh', d[o+68:o+74])
    c = cmap(d, t)
    print(f'FONT {name}: {len(d)//1024} KB, faces {struct.unpack(">I", d[8:12])[0] if d[:4]==b"ttcf" else 1}, em {em}, weight {w}, hhea {a/em:.3f} {de/em:.3f} {g/em:.3f}, typo {ta/em:.3f} {td/em:.3f} {tg/em:.3f}, use-typo {bool(fs&128)}, '
          f'characters {len(c)}, kana {sum(k in c for k in kana)}/{len(kana)}, kanji {sum(k in c for k in kanji)}/{len(kanji)}, hebrew {sum(k in c for k in range(0x5D0,0x5EB))}/27, arabic {sum(k in c for k in range(0x621,0x64B))}/42, hangul {0xAC00 in c}, thai {0xE01 in c}, devanagari {0x905 in c}')

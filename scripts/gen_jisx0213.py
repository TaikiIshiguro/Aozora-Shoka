"""JIS X 0213 の面区点 → Unicode 対応表（バイナリ）を生成する。

Python 標準の euc_jis_2004 コーデック（JIS X 0213:2004 準拠）から作る。
出力形式（リトルエンディアン u32）:
  [0, 2*94*94)  : 面区点ごとの値。0=未定義、最上位ビットが立っていれば
                  下位ビットを「合成列テーブル」の添字とみなす。それ以外はコードポイント。
  以降          : 合成列テーブル（2コードポイントずつ）
使い方: python scripts/gen_jisx0213.py
"""
import struct
from pathlib import Path

out = Path(__file__).resolve().parent.parent / "src-tauri" / "src" / "aozora" / "jisx0213.bin"
values = []
pairs = []
for men in (1, 2):
    for ku in range(1, 95):
        for ten in range(1, 95):
            b = bytes([0xA0 + ku, 0xA0 + ten]) if men == 1 else bytes([0x8F, 0xA0 + ku, 0xA0 + ten])
            try:
                s = b.decode("euc_jis_2004")
            except UnicodeDecodeError:
                values.append(0)
                continue
            if len(s) == 1:
                values.append(ord(s))
            elif len(s) == 2:
                values.append(0x80000000 | len(pairs))
                pairs.append((ord(s[0]), ord(s[1])))
            else:
                values.append(0)
data = struct.pack(f"<{len(values)}I", *values) + b"".join(struct.pack("<II", *p) for p in pairs)
out.write_bytes(data)
print(f"{out.name}: {sum(1 for v in values if v)} 字, 合成列 {len(pairs)}, {len(data)} bytes")

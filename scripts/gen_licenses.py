"""配布する EXE に含まれる第三者ソフトウェアのライセンス一覧（THIRDPARTY-LICENSES.md）を生成する。

対象: Windows 向けリリースに入る Rust クレート（ビルド時だけ使うもの・手続きマクロは除く）、
画面側のバンドルに入る npm パッケージ、Rust 標準ライブラリ、WebView2 ローダー。
使い方: npm install のあとで python scripts/gen_licenses.py（依存関係を更新したら実行し直す）
"""
import html, json, re, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXTRA = Path(__file__).resolve().parent / "licenses"
OUT = ROOT / "THIRDPARTY-LICENSES.md"
TARGET = "x86_64-pc-windows-msvc"
MANIFEST = str(ROOT / "src-tauri" / "Cargo.toml")


def run(*cmd):
    return subprocess.run(cmd, check=True, capture_output=True, encoding="utf-8", cwd=ROOT, shell=cmd[0] == "npx").stdout


def read(p):
    return Path(p).read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip("\n\f ")


def norm(t):
    return re.sub(r"[^a-z0-9]+", " ", t.lower()).strip()


MIT_BODY = read(EXTRA / "webview2-com.txt").split("\n\n", 2)[2]


def split_mit(text):
    """標準の MIT 本文なら著作権表示の行を返す。違う文面なら None"""
    i = text.find("Permission is hereby granted")
    if i < 0 or norm(text[i:]) != norm(MIT_BODY):
        return None
    lines = [l.strip(" \t#*") for l in text[:i].splitlines()]
    return [l for l in lines if l and not re.fullmatch(r"(the )?mit license( \(mit\))?:?|\(?mit\)?", l, re.I)]


def kind(text):
    """ライセンス本文の種別"""
    t = norm(text)
    for key, label in (("mozilla public license version 2 0", "MPL-2.0"), ("cc0 1 0 universal", "CC0-1.0"), ("creative commons legal code", "CC0-1.0"),
                       ("unicode license v3", "Unicode-3.0"), ("boost software license", "BSL-1.0"), ("apache license version 2 0", "Apache-2.0"),
                       ("redistributions in binary form must reproduce", "BSD-3-Clause"), ("this software is provided as is without any express or implied warranty in no event will the authors", "Zlib"),
                       ("permission to use copy modify and or distribute", "ISC"), ("mit no attribution", "MIT-0"), ("permission is hereby granted free of charge", "MIT")):
        if key in t:
            return "MIT-0" if label == "MIT" and "above copyright notice" not in t else label
    return ""


def pick(expr, files):
    """どのライセンスで利用するかを決め、載せるべきファイルを選ぶ（選べるときは MIT を優先）"""
    def named(*keys):
        return [f for f in files if any(k in f.name.lower() for k in keys)]
    e = expr.replace("/", " OR ")
    if " AND " in e:
        dual = "Apache-2.0 OR MIT" in e or "MIT OR Apache-2.0" in e
        return [f for f in files if "copyright" not in f.name.lower() and not (dual and "apache" in f.name.lower())], e
    opts = [o.strip() for o in e.split(" OR ")]
    if "MIT" in opts:
        f = [f for f in named("mit") if "mit0" not in f.name.lower()]
        f = f or [f for f in files if "Permission is hereby granted" in read(f)]
        if f:
            return f[:1], "MIT"
    for o, key in (("MIT-0", "mit0"), ("BSL-1.0", "boost"), ("Zlib", "zlib")):
        if o in opts and named(key):
            return named(key)[:1], o
    return [f for f in files if "copyright" not in f.name.lower()], opts[0] if len(opts) == 1 else e


def crates():
    meta = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET, "--manifest-path", MANIFEST))
    pk = {(p["name"], p["version"]): p for p in meta["packages"]}
    tree = run("cargo", "tree", "--locked", "--manifest-path", MANIFEST, "--target", TARGET, "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}")
    seen = sorted({tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()})
    for name, ver in seen:
        p = pk[(name, ver[1:])]
        if p["source"] is None:
            continue  # このアプリ自身
        d = Path(p["manifest_path"]).parent
        yield name, ver[1:], p["license"] or "", p["repository"] or f"https://crates.io/crates/{name}", d


def npm():
    with tempfile.TemporaryDirectory() as t:
        run("npx", "vite", "build", "--sourcemap", "--outDir", t, "--emptyOutDir", "--logLevel", "error")
        names = set()
        for m in Path(t).rglob("*.map"):
            for s in json.loads(read(m))["sources"]:
                if s and (g := re.search(r"node_modules/((?:@[^/]+/)?[^/]+)/", s)):
                    names.add(g[1])
    for n in sorted(names):
        d = ROOT / "node_modules" / n
        p = json.loads(read(d / "package.json"))
        yield n, p["version"], p["license"], f"https://www.npmjs.com/package/{n}", d


def rust_std():
    """標準ライブラリに組み込まれるクレートを、rustup の文書の著作権表示と突き合わせる"""
    root = Path(run("rustc", "--print", "sysroot").strip())
    libs = {re.sub(r"^lib|-[0-9a-f]+$", "", f.stem) for f in (root / "lib/rustlib" / TARGET / "lib").glob("*.rlib")}
    doc = read(root / "share/doc/rust/COPYRIGHT-library.html")
    for sec in re.split(r"(?=<h3[^>]*>📦)", doc)[1:]:
        full = html.unescape(re.search(r"📦\s*([^<]+)", sec)[1]).strip()
        name, ver = full.rsplit("-", 1)
        if name.replace("-", "_") not in libs:
            continue
        for body in re.findall(r"<pre>(.*?)</pre>", sec, re.S):
            t = html.unescape(re.sub(r"<[^>]+>", "", body)).strip()
            if (c := split_mit(t)) is not None:
                yield name, ver, c
                break
    ver = run("rustc", "--version").split()[1]
    mit = next(p for p in (root / "share/doc/rust/licenses").glob("MIT*"))
    yield "Rust 標準ライブラリ（std・core・alloc）", ver, ["Copyright (c) The Rust Project Contributors"] if mit else []


mit_rows, texts, table, problems = [], {}, [], []
npm_names = set()


def add(name, ver, expr, url, d):
    files = sorted(f for f in d.iterdir() if f.is_file() and re.match(r"(licen|copying|notice|unlicen|copyright)", f.name, re.I) and f.suffix != ".spdx")
    if not files:  # 同梱されていないものは、同じ開発元の原文を使う
        src = {"webview2-com": EXTRA / "webview2-com.txt", "webview2-com-sys": EXTRA / "webview2-com.txt",
               "alloc-stdlib": DIRS.get("alloc-no-stdlib", Path()) / "LICENSE", "selectors": DIRS.get("cssparser", Path()) / "LICENSE",
               "@tauri-apps/plugin-dialog": ROOT / "node_modules/@tauri-apps/api/LICENSE-MIT"}.get(name)
        if not src:
            problems.append(f"{name} {ver}: ライセンス本文がありません（{expr}）")
            return
        files = [src]
    chosen, used = pick(expr, files)
    chosen += [f for f in files if "notice" in f.name.lower() and f not in chosen and "Apache" in used]
    if not chosen:
        problems.append(f"{name} {ver}: 載せるファイルを選べません（{expr}）")
    if " OR " in used:  # 1つのファイルだけが入っているものは、その本文のライセンスで利用する
        used = " AND ".join(dict.fromkeys(kind(read(f)) or used for f in chosen))
    table.append((name, ver, url, used))
    for f in chosen:
        t = read(f)
        c = split_mit(t)
        if c is not None:
            mit_rows.append((name, ver, c))
        else:
            texts.setdefault(norm(t), [t, kind(t) or used, []])[2].append(f"{name} {ver}")


rs = list(crates())
DIRS = {n: d for n, _, _, _, d in rs}
for r in rs:
    add(*r)
n_rs = len(table)
for r in npm():
    npm_names.add(r[0])
    add(*r)
std = list(rust_std())
mit_rows += std
loader = read(EXTRA / "webview2-loader.txt")
texts[norm(loader)] = [loader, "BSD-3-Clause", ["Microsoft Edge WebView2 SDK（WebView2Loader）"]]

if problems:
    sys.exit("\n".join(problems))

esc = lambda s: s.replace("|", "\\|").replace("<", "&lt;").replace(">", "&gt;")
o = []
o.append("""# 第三者ソフトウェアのライセンス

青空書架の EXE には、下記の第三者ソフトウェアが含まれています。それぞれのライセンス条件に従い、著作権表示とライセンス本文を掲載します。複数のライセンスから選べるものは、「適用」欄のライセンスで利用しています。

このファイルは `scripts/gen_licenses.py` で生成しています。依存関係を更新したときは実行し直してください。

## 目次

- [含まれるソフトウェア](#含まれるソフトウェア)
- [MPL-2.0 のソフトウェアのソースコード](#mpl-20-のソフトウェアのソースコード)
- [その他のデータ・実行環境](#その他のデータ実行環境)
- [MIT License](#mit-license)
- [その他のライセンス本文](#その他のライセンス本文)

## 含まれるソフトウェア
""")
def rows(items):
    o.append("| 名称 | バージョン | 適用 |\n|---|---|---|")
    o.extend(f"| [{n}]({u}) | {v} | {l} |" for n, v, u, l in items)
    o.append("")
o.append("### 画面側（npm パッケージ）\n"); rows([t for t in table[n_rs:]])
o.append("### 実行環境・ローダー\n\n| 名称 | バージョン | 適用 |\n|---|---|---|")
o.append(f"| [Rust 標準ライブラリ](https://github.com/rust-lang/rust)（標準ライブラリを構成するクレート: {'、'.join(f'{n} {v}' for n, v, _ in std[:-1])}） | {std[-1][1]} | MIT |")
o.append("| [Microsoft Edge WebView2 SDK](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3650.58)（WebView2Loader） | 1.0.3650.58 | BSD-3-Clause |\n")
o.append(f"### 本体側（Rust クレート）\n\n<details>\n<summary>{n_rs}件の一覧を表示</summary>\n"); rows(table[:n_rs]); o.append("</details>\n")
mpl = [t for t in table if t[3] == "MPL-2.0"]
o.append("## MPL-2.0 のソフトウェアのソースコード\n\n次のソフトウェアは Mozilla Public License 2.0 で提供されています。いずれも変更せずに使っており、ソースコードは下記から入手できます。\n")
o.extend(f"- {n} {v}: <https://crates.io/crates/{n}/{v}>（[リポジトリ]({u})）" for n, v, u, _ in mpl)
o.append("""
## その他のデータ・実行環境

- **外字の変換表**（`src-tauri/src/aozora/jisx0213.bin`）: JIS X 0213:2004 の面区点と Unicode の対応を、Python 標準の `euc_jis_2004` コーデックの変換結果から作成しています（`scripts/gen_jisx0213.py`）。Python 本体のコードは含みません。
- **Microsoft Edge WebView2 ランタイム**: Windows に入っているものを利用しており、EXE には含みません。
- **フォント**: 端末に入っているものを利用しており、EXE には含みません。
- **青空文庫の作品・作品リスト**: EXE には含みません。利用者の操作で青空文庫から取得します。利用条件は、各作品の図書カードと青空文庫の「収録ファイルの取り扱い規準」に従ってください。

## MIT License

次のソフトウェアは、表の著作権表示と、その下のライセンス本文で提供されています。

<details>
<summary>著作権表示の一覧を表示</summary>

| 名称 | 著作権表示 |
|---|---|""")
o.extend(f"| {n} {v} | {'<br>'.join(map(esc, c)) or '（原文に個別の著作権表示なし）'} |" for n, v, c in mit_rows)
o.append(f"\n</details>\n\n```text\nMIT License\n\n{MIT_BODY}\n```\n\n## その他のライセンス本文\n")
for t, used, pk in sorted(texts.values(), key=lambda x: (x[1], x[2])):
    o.append(f"<details>\n<summary>{used}: {'、'.join(pk)}</summary>\n\n````text\n{t}\n````\n\n</details>\n")
OUT.write_text("\n".join(o), encoding="utf-8", newline="\n")
print(f"クレート {n_rs}、npm {len(npm_names)}、標準ライブラリの構成 {len(std) - 1}、MIT {len(mit_rows)} 件、その他の本文 {len(texts)} 種 → {OUT.name}（{OUT.stat().st_size // 1024}KB）")

#!/usr/bin/env python3
"""
Self-contained single-file HTML bundler for Bass Synth.
Reads compiled wasm32-unknown-unknown release binary, inlines CSS + base64 WASM +
concatenated ES modules wrapped in an IIFE, and outputs dist/bass-synth.html + docs/index.html (GitHub Pages).
"""

import argparse
import base64
import difflib
import tempfile
import time
import pathlib
import re
import shutil
import subprocess
import sys

ROOT_DIR = pathlib.Path(__file__).resolve().parent.parent
WASM_PATH = ROOT_DIR / "target" / "wasm32-unknown-unknown" / "release" / "bass_synth_wasm.wasm"
WEB_DIR = ROOT_DIR / "web"
INDEX_HTML_PATH = WEB_DIR / "index.html"
CSS_PATH = WEB_DIR / "styles" / "app.css"
MOBILE_CSS_PATH = WEB_DIR / "styles" / "mobile.css"
DIST_HTML_PATH = ROOT_DIR / "dist" / "bass-synth.html"
PAGES_HTML_PATH = ROOT_DIR / "docs" / "index.html"

import os

MODULE_ORDER = [
    "ui-theme.js",
    "worklet-code.js",
    "web-audio.js",
    "ui-knob.js",
    "file-store.js",
    "asset-import.js",
    "device-store.js",
    "content-packs.js",
    "ui-shell.js",
    "ui-resize.js",
    "mod-assign.js",
    "ui-lfo.js",
    "ui-curve-edit.js",
    "seq-data.js",
    "ui-seq.js",
    "ui-arp.js",
    "ui-clip.js",
    "ui-library.js",
    "ui-preset-sheet.js",
    "ui-preset-browser.js",
    "ui-pages.js",
    "conv-ir.js",
    "ui-fx.js",
    "ui-multisample.js",
    "ui-synth.js",
    "ui-eq.js",
    "ui-keyboard.js",
    "ref-preset-import.js",
    "main.js",
]

IMPORT_RE = re.compile(
    r"^import\s+(?:[\s\S]*?\s+from\s+)?['\"][^'\"]+['\"]\s*;?[ \t]*\n?",
    re.MULTILINE,
)
EXPORT_DECL_RE = re.compile(
    r"^export\s+(?=(?:async\s+function|function|class|const|let|var)\b)",
    re.MULTILINE,
)
EXPORT_DEFAULT_RE = re.compile(r"^export\s+default\s+", re.MULTILINE)
EXPORT_BRACE_RE = re.compile(r"^export\s*\{[^}]*\}\s*;?[ \t]*\n?", re.MULTILINE)
CLOSING_SCRIPT_RE = re.compile(r"</script", re.IGNORECASE)


def ensure_wasm_built(rebuild: bool) -> bytes:
    if rebuild or not WASM_PATH.is_file():
        cmd = [
            "cargo",
            "build",
            "--manifest-path",
            str(ROOT_DIR / "Cargo.toml"),
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "bass-synth-wasm",
        ]
        print(f"Building WASM: {' '.join(cmd)}")
        subprocess.run(cmd, check=True, cwd=str(ROOT_DIR))
    if not WASM_PATH.is_file():
        raise FileNotFoundError(f"Expected WASM binary not found at {WASM_PATH}")
    return WASM_PATH.read_bytes()


def strip_esm_syntax(source: str) -> str:
    cleaned = IMPORT_RE.sub("", source)
    cleaned = EXPORT_DECL_RE.sub("", cleaned)
    cleaned = EXPORT_DEFAULT_RE.sub("", cleaned)
    cleaned = EXPORT_BRACE_RE.sub("", cleaned)
    return cleaned


FONT_URL_RE = re.compile(r"url\(\s*[\"']?(?P<path>(?:\.\./|\./)?fonts/[A-Za-z0-9._-]+\.woff2)[\"']?\s*\)")
FONT_MIME = {".woff2": "font/woff2"}


def inline_fonts(css_text: str, css_dir: pathlib.Path) -> str:
    """Replaces every url(fonts/*.woff2) with a data: URI, so the single file carries its fonts."""

    def data_uri(match: re.Match) -> str:
        rel = match.group("path")
        font_path = (css_dir / rel).resolve()
        if not font_path.is_file():
            raise FileNotFoundError(f"Font not found: {font_path}")
        mime = FONT_MIME[font_path.suffix]
        b64 = base64.b64encode(font_path.read_bytes()).decode("ascii")
        return f"url(data:{mime};base64,{b64})"

    return FONT_URL_RE.sub(data_uri, css_text)


def render_bundle(rebuild_wasm: bool = False) -> str:
    wasm_bytes = ensure_wasm_built(rebuild_wasm)
    wasm_b64 = base64.b64encode(wasm_bytes).decode("ascii")

    html_template = INDEX_HTML_PATH.read_text(encoding="utf-8")
    css_text = inline_fonts(CSS_PATH.read_text(encoding="utf-8"), CSS_PATH.parent)
    css_text = re.sub(r"</style", r"<\/style", css_text, flags=re.IGNORECASE)
    mobile_css_text = inline_fonts(MOBILE_CSS_PATH.read_text(encoding="utf-8"), MOBILE_CSS_PATH.parent)
    mobile_css_text = re.sub(r"</style", r"<\/style", mobile_css_text, flags=re.IGNORECASE)

    unlisted = sorted(p.name for p in (WEB_DIR / "src").glob("*.js") if p.name not in MODULE_ORDER)
    if unlisted:
        raise SystemExit(f"web/src modules missing from MODULE_ORDER: {', '.join(unlisted)}")

    module_chunks = []
    for mod_name in MODULE_ORDER:
        mod_path = WEB_DIR / "src" / mod_name
        raw_js = mod_path.read_text(encoding="utf-8")
        stripped_js = strip_esm_syntax(raw_js)
        module_chunks.append(f"// === {mod_name} ===\n{stripped_js.strip()}\n")

    iife_body = "\n".join(module_chunks)
    inline_script = (
        "(() => {\n"
        "'use strict';\n"
        f'window.__BASS_SYNTH_WASM_B64__ = "{wasm_b64}";\n'
        f'window.__BUILD_ID__ = "{time.strftime("%m-%d %H:%M", time.gmtime())} UTC";\n\n'
        f"{iife_body}\n"
        "})();\n"
    )
    inline_script = CLOSING_SCRIPT_RE.sub(r"<\\/script", inline_script)

    css_tag_re = re.compile(
        r"<link\s+rel=[\"']stylesheet[\"']\s+href=[\"']\./styles/app\.css[\"']\s*/?>",
        re.IGNORECASE,
    )
    mobile_css_tag_re = re.compile(
        r"<link\s+rel=[\"']stylesheet[\"']\s+href=[\"']\./styles/mobile\.css[\"']\s*/?>",
        re.IGNORECASE,
    )
    script_tag_re = re.compile(
        r"<script\s+type=[\"']module[\"']\s+src=[\"']\./src/main\.js[\"']\s*></script>",
        re.IGNORECASE,
    )

    if not css_tag_re.search(html_template):
        raise RuntimeError("Could not find stylesheet <link> placeholder in web/index.html")
    if not mobile_css_tag_re.search(html_template):
        raise RuntimeError("Could not find mobile stylesheet <link> placeholder in web/index.html")
    if not script_tag_re.search(html_template):
        raise RuntimeError("Could not find module <script> placeholder in web/index.html")

    bundled_html = css_tag_re.sub(
        lambda _: f'<style id="app-styles">\n{css_text}\n</style>',
        html_template,
        count=1,
    )
    bundled_html = mobile_css_tag_re.sub(
        lambda _: f'<style id="mobile-styles">\n{mobile_css_text}\n</style>',
        bundled_html,
        count=1,
    )
    bundled_html = script_tag_re.sub(
        lambda _: f"<script>\n{inline_script}</script>",
        bundled_html,
        count=1,
    )
    print(f"WASM bytes: {len(wasm_bytes)} (base64 chars: {len(wasm_b64)})")
    return bundled_html


def build_bundle(rebuild_wasm: bool = False) -> pathlib.Path:
    bundled_html = render_bundle(rebuild_wasm)
    DIST_HTML_PATH.parent.mkdir(parents=True, exist_ok=True)
    DIST_HTML_PATH.write_text(bundled_html, encoding="utf-8")

    PAGES_HTML_PATH.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(DIST_HTML_PATH, PAGES_HTML_PATH)

    link_packs_into_dist()

    dist_size = DIST_HTML_PATH.stat().st_size
    mirror_size = PAGES_HTML_PATH.stat().st_size
    print(f"Bundled HTML: {DIST_HTML_PATH} ({dist_size} bytes)")
    print(f"GitHub Pages copy: {PAGES_HTML_PATH} ({mirror_size} bytes)")
    return DIST_HTML_PATH


BUILD_ID_RE = re.compile(r'window\.__BUILD_ID__ = "[^"]*";')


def check_bundle(rebuild_wasm: bool = False) -> int:
    """Builds into a temp file and compares it with docs/index.html, ignoring the build stamp."""
    with tempfile.TemporaryDirectory() as tmp:
        fresh_path = pathlib.Path(tmp) / "index.html"
        fresh_path.write_text(render_bundle(rebuild_wasm), encoding="utf-8")
        fresh = BUILD_ID_RE.sub("", fresh_path.read_text(encoding="utf-8"))
    current = BUILD_ID_RE.sub("", PAGES_HTML_PATH.read_text(encoding="utf-8"))
    if fresh == current:
        print(f"{PAGES_HTML_PATH.relative_to(ROOT_DIR)} is up to date")
        return 0
    diff = difflib.unified_diff(current.splitlines(), fresh.splitlines(), "docs/index.html", "fresh build", lineterm="", n=1)
    diff = [l if len(l) <= 160 else l[:160] + " ..." for l in diff]
    print("\n".join(diff[:60]) + ("\n..." if len(diff) > 60 else ""))
    print(f"{PAGES_HTML_PATH.relative_to(ROOT_DIR)} is stale: run scripts/build_bundle.py")
    return 1


def link_packs_into_dist() -> None:
    """The page fetches ./packs/ relative to itself: docs/packs is the tracked copy, dist/ points at it."""
    src = PAGES_HTML_PATH.parent / "packs"
    dst = DIST_HTML_PATH.parent / "packs"
    if not src.is_dir() or dst.is_symlink() or dst.exists():
        return
    try:
        dst.symlink_to(os.path.relpath(src, dst.parent), target_is_directory=True)
    except OSError:
        shutil.copytree(src, dst)


def main() -> int:
    parser = argparse.ArgumentParser(description="Build single-file bass-synth.html bundle")
    parser.add_argument(
        "--rebuild-wasm",
        action="store_true",
        help="Force rebuild of wasm32-unknown-unknown release binary before bundling",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Build into a temp file and fail if docs/index.html differs (build stamp ignored); writes nothing",
    )
    args = parser.parse_args()
    if args.check:
        return check_bundle(rebuild_wasm=args.rebuild_wasm)
    build_bundle(rebuild_wasm=args.rebuild_wasm)
    return 0


if __name__ == "__main__":
    sys.exit(main())

# Fonts

The interface fonts, latin subset, as served by Google Fonts. They are inlined into the
single-file build by `scripts/build_bundle.py`; `web/index.html` loads them from here when it is served unbundled.

| File | Family | Weight | Licence |
| --- | --- | --- | --- |
| `sans-400.woff2`, `sans-500.woff2`, `sans-600.woff2` | Barlow | 400, 500, 600 | SIL OFL 1.1, `OFL-barlow.txt` |
| `sans-cond-500.woff2`, `sans-cond-600.woff2`, `sans-cond-700.woff2` | Barlow Semi Condensed | 500, 600, 700 | SIL OFL 1.1, `OFL-barlowsemicondensed.txt` |
| `mono-400.woff2`, `mono-500.woff2` | IBM Plex Mono | 400, 500 | SIL OFL 1.1, `OFL-ibmplexmono.txt` |

The stylesheet names them by role (`Bass Sans`, `Bass Sans Condensed`, `Bass Mono`), not by product.

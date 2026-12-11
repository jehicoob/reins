# Fuentes empaquetadas

Fuentes locales de la interfaz (ver `DESIGN.md`, «Tipografía e iconografía»). Se sirven desde
el mismo origen que la aplicación: no hay peticiones de red y la CSP no cambia.

| Archivo | Familia | Origen | Versión | Licencia | SHA-256 |
|---|---|---|---|---|---|
| `MonaSans-VF.woff2` | Mona Sans (variable `wdth`, `opsz`, `wght`) | `github/mona-sans`, `mona-sans-variable-v2.0.27.zip`, archivo `MonaSansVF[wdth,opsz,wght].ttf`, subconjunto latino convertido a WOFF2 con fontTools 4.60.1 | 2.0.27 | SIL OFL 1.1 (`OFL-MonaSans.txt`) | `74f8d1a44d4f86914c36d1006df23e681c5c2a722f4dc718c9c52e02177e983a` |
| `GeistMono-VF.woff2` | Geist Mono (variable `wght`) | `vercel/geist-font`, `geist-font-v1.9.2.zip`, `GeistMono/webfonts/GeistMono[wght].woff2`, sin cambios | 1.9.2 | SIL OFL 1.1 (`OFL-GeistMono.txt`) | `5d93ee62680bbec1abc5405c2658311f9396f6f9a821ef8551ec463887e600d4` |

Subconjunto de Mona Sans: latín básico y suplemento (U+0000–00FF), puntuación general,
flechas, símbolos de teclado (⌘ ⌥ ⇧ ⏎) y formas geométricas.

#!/bin/sh
# Genera los datos de la prueba visual a partir de la configuración REAL del equipo, solo
# con órdenes de lectura del CLI (nunca escribe configuración ni muestra valores de variables).
# Sirve para revisar el Lienzo con datos reales: http://localhost:5173/e2e/index.html?fixtures=real
# La carpeta de salida está en .gitignore: contiene rutas y nombres personales.
# Uso: sh app/e2e/generate-real-fixtures.sh   (requiere `cargo build -p reins-core`)
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN="$ROOT/target/debug/reins"
OUT="$ROOT/app/e2e/fixtures-real"
rm -rf "$OUT"
mkdir -p "$OUT"
# Lo que el CLI no tenga para el equipo (por ejemplo, sin política) se toma de los datos de ejemplo.
cp "$ROOT"/app/e2e/fixtures/*.json "$OUT/"
reins() { "$BIN" --json "$@"; }

reins status > "$OUT/status.json"
reins plan > "$OUT/plan.json"
reins profile list > "$OUT/profiles.json"
ACTIVE=$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print((d.get("active_profile") or ["personal"])[0])' "$OUT/status.json")
reins profile show "$ACTIVE" > "$OUT/profile-$ACTIVE.json"
reins policy show > "$OUT/policy.json" 2>/dev/null || true
reins library list > "$OUT/library.json"
reins settings show > "$OUT/security.json"
reins env list > "$OUT/env.json"
echo "Datos reales generados en $OUT"

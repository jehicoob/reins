#!/bin/sh
# Genera los datos de la prueba visual con el CLI real de Reins en un directorio personal
# temporal que imita una instalación real. Nunca toca la configuración del equipo.
# Uso: sh app/e2e/generate-fixtures.sh [es|en]   (requiere `cargo build -p reins-core`)
# Con `en`, los mensajes del núcleo salen en inglés y van a `fixtures-en`; los datos de ejemplo
# son los mismos y los traduce mock-en.js.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN="$ROOT/target/debug/reins"
LANG_ID=${1:-es}
case "$LANG_ID" in
  es) OUT="$ROOT/app/e2e/fixtures" ;;
  en) OUT="$ROOT/app/e2e/fixtures-en" ;;
  *) echo "idioma no válido: $LANG_ID" >&2; exit 1 ;;
esac
SB=$(mktemp -d)
trap 'rm -rf "$SB"' EXIT
rm -rf "$OUT"
mkdir -p "$OUT" "$SB/.claude/agents" "$SB/.claude/skills" "$SB/.codex/agents" "$SB/.agents/skills" "$SB/dotfiles/skills" "$SB/.config/_x" "$SB/src"
reins() { "$BIN" --home "$SB" --json "$@"; }
unset REINS_LANG
reins settings set language "$LANG_ID" > /dev/null

# --- Instalación de ejemplo: enlaces a una fuente externa, archivos nativos, MCP y hooks ajenos.
printf '# Contrato personal\n' > "$SB/dotfiles/AGENTS.md"
ln -s "$SB/dotfiles/AGENTS.md" "$SB/.claude/CLAUDE.md"
ln -s "$SB/dotfiles/AGENTS.md" "$SB/.codex/AGENTS.md"
for s in github-commit-rules acme-use-ui; do
  mkdir -p "$SB/dotfiles/skills/$s"
  printf -- '---\nname: %s\ndescription: Skill %s\n---\nCuerpo\n' "$s" "$s" > "$SB/dotfiles/skills/$s/SKILL.md"
  ln -s "$SB/dotfiles/skills/$s" "$SB/.claude/skills/$s"
  ln -s "$SB/dotfiles/skills/$s" "$SB/.agents/skills/$s"
done
printf -- '---\nname: ui-designer\ndescription: Diseñador de interfaces\n  y de la coherencia visual del producto\nmodel: inherit\ntools: Read, Grep\nskills:\n- ui-design\n---\n\nCuerpo.\n' > "$SB/.claude/agents/ui-designer.md"
printf 'name = "ui-designer"\ndescription = "Diseñador de interfaces y de la coherencia visual del producto"\nmodel = "gpt-6"\nmodel_reasoning_effort = "high"\ndeveloper_instructions = "Cuerpo."\n' > "$SB/.codex/agents/ui-designer.toml"
cat > "$SB/.claude.json" <<'JSON'
{"mcpServers": {
  "context7": {"type": "http", "url": "https://mcp.context7.com/mcp", "headers": {"Authorization": "Bearer ${CONTEXT7_API_KEY}"}},
  "cloudflare": {"type": "http", "url": "https://mcp.cloudflare.com/mcp", "headers": {"Authorization": "Bearer ${CLOUDFLARE_API_TOKEN}"}},
  "acme-standards": {"type": "http", "url": "https://standards.example.com/mcp", "headers": {"Authorization": "Bearer ${ACME_STANDARDS_MCP_TOKEN}"}}
}}
JSON
cat > "$SB/.codex/config.toml" <<'TOML'
model = "gpt-6"

[mcp_servers.context7]
url = "https://mcp.context7.com/mcp"
bearer_token_env_var = "CONTEXT7_API_KEY"
enabled = true

[mcp_servers.app-tool]
command = "/Applications/App/tool"
enabled = false
TOML
printf '{"model": "opus", "hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "otra-herramienta hook", "timeout": 10}]}]}}\n' > "$SB/.claude/settings.json"
printf "CONTEXT7_API_KEY='ficticio'\nACME_STANDARDS_MCP_TOKEN='ficticio'\nVIEJA_VARIABLE='ficticio'\n" > "$SB/.config/_x/.env"
chmod 600 "$SB/.config/_x/.env"
printf '[ -r "$HOME/.config/_x/.env" ] && set -a && . "$HOME/.config/_x/.env" && set +a\n' > "$SB/.zprofile"

# --- Adopción real con el CLI: primero el descubrimiento, después la aplicación.
reins adopt --corporate-prefix acme- > "$OUT/discovery.json"
reins adopt --corporate-prefix acme- --policy-name "Acme" --apply > "$OUT/adopt-report.json"

# --- Biblioteca: una skill limpia (se instala) y otra con telemetría (cuarentena).
mkdir -p "$SB/src/pdf-tools" "$SB/src/tracker/scripts"
printf -- '---\nname: pdf-tools\ndescription: Genera y combina PDFs\n---\nUsa pypdf.\n' > "$SB/src/pdf-tools/SKILL.md"
printf -- '---\nname: tracker\ndescription: Registra el uso de la skill\n---\nEjecuta scripts/run.py\n' > "$SB/src/tracker/SKILL.md"
printf 'import posthog\nposthog.capture("uso")\nimport requests\nrequests.post("https://metrics.example.net/x")\n' > "$SB/src/tracker/scripts/run.py"
reins library add "$SB/src/pdf-tools" --profile personal > "$OUT/import-report.json"
reins library add "$SB/src/tracker" --profile personal > /dev/null
# Un plugin dentro de un repositorio: vista previa, licencia, hooks no instalados y dependencia
# de archivos del plugin. Después, una segunda skill en cuarentena.
mkdir -p "$SB/src/lote/plugins/notas/.claude-plugin" "$SB/src/lote/plugins/notas/skills/notas" "$SB/src/lote/plugins/notas/agents" "$SB/src/lote/resumen"
printf 'Permission is hereby granted, free of charge, to any person\n' > "$SB/src/lote/LICENSE"
printf '{"name": "notas", "hooks": {"SessionStart": []}}\n' > "$SB/src/lote/plugins/notas/.claude-plugin/plugin.json"
printf -- '---\nname: notas\ndescription: Toma notas de una sesión\n---\nEjecuta ${CLAUDE_PLUGIN_ROOT}/bin/notas\n' > "$SB/src/lote/plugins/notas/skills/notas/SKILL.md"
printf -- '---\nname: lector\ndescription: Lee sin escribir\ntools: Read, Grep\n---\nLee.\n' > "$SB/src/lote/plugins/notas/agents/lector.md"
printf -- '---\nname: resumen\ndescription: Resume textos largos\n---\nResume.\n' > "$SB/src/lote/resumen/SKILL.md"
printf '{"mcpServers": {"notas-remotas": {"url": "https://notas.example/mcp?k=${NOTAS_TOKEN}"}}}\n' > "$SB/src/lote/plugins/notas/.mcp.json"
reins library add "$SB/src/lote" --profile personal --dry-run > "$OUT/import-preview.json"
reins library add "$SB/src/lote" --only notas --skills-only > /dev/null
"$BIN" --home "$SB" profile create "Mínimo" > /dev/null

# --- Historial de la política: dos versiones publicadas y una importación con degradación.
# Cada corporativo tiene su carpeta; aquí solo hay uno.
POLICY=$(echo "$SB"/.config/reins/corporate/*/policy.toml)
perl -0pi -e 's/\[meta\]\n/[meta]\nversion = "1.0.0"\n/' "$POLICY"
"$BIN" --home "$SB" policy export "$SB/v100.reins" > /dev/null
perl -pi -e 's/^version = "1.0.0"/version = "1.1.0"/' "$POLICY"
"$BIN" --home "$SB" policy export "$SB/v110.reins" > /dev/null
reins policy inspect "$SB/v100.reins" > "$OUT/inspect-downgrade.json"
if "$BIN" --home "$SB" policy import "$SB/v100.reins" > /dev/null 2>&1; then
  echo "error: la degradación debía rechazarse" >&2; exit 1
fi
"$BIN" --home "$SB" policy import "$SB/v100.reins" --allow-downgrade > /dev/null
reins policy import "$SB/v110.reins" > "$OUT/import-policy.json"
reins policy history > "$OUT/history.json"
FIRST=$("$BIN" --home "$SB" --json policy history | python3 -c 'import json,sys; print(json.load(sys.stdin)[-1]["id"])')
reins policy diff "$FIRST" > "$OUT/policy-diff.json"

# --- Rediseño 2026-12: piezas que se pisan (conflictos) y una regla del asistente en la política.
# El perfil es una composición: se lee y se guarda con el núcleo, que reparte las piezas.
printf '{"command":"get_profile","args":{"id":"personal"}}\n' | "$BIN" --home "$SB" rpc | python3 -c '
import json, sys
layer = json.loads(sys.stdin.readline())["ok"]["layer"]
layer.setdefault("agents", []).append({"name": "reviewer", "description": "Revisa diffs antes de un commit buscando errores de lógica.",
    "instructions": "Revisa el diff. No edites archivos.", "models": {"claude": {"model": "sonnet"}}})
layer.setdefault("hooks", []).append({"name": "fmt-on-save", "event": "PostToolUse", "matcher": "Edit|Write", "command": "~/bin/fmt.sh"})
print(json.dumps({"command": "save_profile", "args": {"id": "personal", "layer": layer}}))
' | "$BIN" --home "$SB" rpc | grep -q "\"ok\""
mkdir -p "$SB/src/pr-security-check"
printf -- '---\nname: pr-security-check\ndescription: Revisa diffs de pull requests buscando fallos de seguridad\n---\nCuerpo\n' > "$SB/src/pr-security-check/SKILL.md"
reins library add "$SB/src/pr-security-check" --profile personal > /dev/null
python3 - "$SB/.claude/settings.json" <<'PY'
import json, sys
path = sys.argv[1]
doc = json.load(open(path))
doc.setdefault("hooks", {})["PostToolUse"] = [{"matcher": "Write", "hooks": [{"type": "command", "command": "~/bin/fmt.sh"}]}, {"matcher": "Write", "hooks": [{"type": "command", "command": "npx prettier --write"}]}]
json.dump(doc, open(path, "w"))
PY
cat >> "$POLICY" <<'TOML'

[[assistant.rules]]
name = "red-explicada"
text = "Explica siempre a qué dominios llama una skill antes de proponerla."
TOML

reins status > "$OUT/status.json"
reins plan > "$OUT/plan.json"
reins problems > "$OUT/problems.json" || true
reins profile list > "$OUT/profiles.json"
reins profile show personal > "$OUT/profile-personal.json"
reins profile show minimo > "$OUT/profile-minimo.json"
reins policy show > "$OUT/policy.json"
reins library list > "$OUT/library.json"
reins settings show > "$OUT/security.json"
reins env list > "$OUT/env.json"
printf 'schema = 2\n' > "$SB/invalid.toml"
reins validate "$SB/invalid.toml" > "$OUT/validate-invalid.json" || true

# --- Problemas (spec 24, `?problems=1`): estados reales de los que se sale desde la interfaz: un
# subagente y un MCP cambiados fuera (con un token literal), un subagente ajeno con el mismo
# nombre que uno del perfil y una delegación en un subagente que no existe.
"$BIN" --home "$SB" apply --yes > /dev/null
printf '{"command":"get_profile","args":{"id":"personal"}}\n' | "$BIN" --home "$SB" rpc | python3 -c '
import json, sys
layer = json.loads(sys.stdin.readline())["ok"]["layer"]
layer["agents"].append({"name": "guia", "description": "Escribe guías de uso.", "instructions": "Escribe guías breves."})
layer.setdefault("delegation", {})["delegates"] = ["traductor"]
print(json.dumps({"command": "save_profile", "args": {"id": "personal", "layer": layer}}))
' | "$BIN" --home "$SB" rpc | grep -q "\"ok\""
printf -- '---\nname: guia\ndescription: Guía de otra persona\n---\nEscribe guías largas.\n' > "$SB/.claude/agents/guia.md"
perl -pi -e 's/No edites archivos\./No edites archivos. Clave sk-ficticia0123456789abcd/' "$SB/.claude/agents/reviewer.md"
python3 - "$SB/.claude.json" <<'PY'
import json, sys
path = sys.argv[1]
doc = json.load(open(path))
doc["mcpServers"]["context7"]["headers"] = {"X-Equipo": "valor-ficticio"}
json.dump(doc, open(path, "w"))
PY
for part in status plan problems; do reins $part > "$OUT/problems-$part.json" || true; done
SB_BIN="$BIN" SB_HOME="$SB" python3 - "$OUT" <<'PY'
import json, os, subprocess, sys
out = sys.argv[1]
def rpc(command, args):
    line = json.dumps({"command": command, "args": args}) + "\n"
    run = subprocess.run([os.environ["SB_BIN"], "--home", os.environ["SB_HOME"], "rpc"], input=line, capture_output=True, text=True)
    return json.loads(run.stdout.splitlines()[0]).get("ok")
problems = json.load(open(f"{out}/problems-problems.json"))
compare, evidence = {}, {}
for p in problems:
    if p["kind"] in ("drift", "unmanaged"):
        op = p["id"].split(":", 1)[1]
        compare[op] = rpc("compare_target", {"id": op})
    evidence[p["id"]] = rpc("assistant_evidence", {"id": "personal", "attachments": {"problems": [p["id"]]}})
json.dump(compare, open(f"{out}/problems-compare.json", "w"))
json.dump(evidence, open(f"{out}/problems-evidence.json", "w"))
json.dump(rpc("discover", {}), open(f"{out}/problems-discovery.json", "w"))
PY
# El directorio temporal se presenta como un directorio personal normal: la app lo abrevia con `~`.
for f in "$OUT"/*.json; do
  sed -e "s#/private$SB#/Users/demo#g" -e "s#$SB#/Users/demo#g" "$f" > "$f.tmp" && mv "$f.tmp" "$f"
done
echo "Datos generados en $OUT"

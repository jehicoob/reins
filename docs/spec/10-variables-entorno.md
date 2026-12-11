# 10 · Variables de entorno

Los perfiles **nunca guardan valores**: solo nombres. Los valores viven en un archivo privado.

## Almacén

- Por defecto `$REINS_HOME/env`; `settings.toml` puede apuntar a un `.env` existente
  (`env_file`), por ejemplo el que ya carga la shell. La adopción lo detecta leyendo
  `~/.zprofile`, `~/.zshrc` y equivalentes.
- Permisos `0600`. Reins se niega a usar un enlace simbólico, un archivo de otro usuario o
  uno legible por otros.
- Escribir un valor conserva el resto de líneas y comentarios. Reins nunca devuelve
  valores a la interfaz ni los escribe en los archivos de los clientes.

## Cómo llegan a los clientes

Claude Code expande `${VAR}` en sus MCP y Codex lee `bearer_token_env_var`,
`env_http_headers` y `env_vars`: ambos toman las variables del entorno de su proceso. Por
eso la shell debe cargar el almacén; Reins detecta si lo hace y, si no, ofrece la línea
para `~/.zprofile`. Las aplicaciones abiertas desde el Dock no heredan esas variables.

## Requisitos

| Fuente | Nivel |
|---|---|
| MCP (`bearer_env`, `header_env`, `env_vars`) | Imprescindible: genera un aviso si falta |
| Capa (`[[env]]`, con descripción) | Imprescindible salvo `required = false` |
| Skill (referencias detectadas en sus archivos) | Orientativo: no genera aviso |

En las skills se reconocen `${VAR}`, `os.environ`, `os.getenv`, `process.env`, `ENV[…]`,
`env::var` y `$VAR` en scripts de shell (descartando las que el propio script asigna).
Los patrones documentados como `JIRA_<PERFIL>_URL` se cumplen con cualquier variable que
encaje.

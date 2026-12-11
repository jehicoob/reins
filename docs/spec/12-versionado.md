# 12 · Versiones de la política corporativa

Pregunta que responde: ¿cómo se identifica cada versión de la política, cómo se recupera
una anterior y qué ocurre al importar una versión más antigua?

## Versión declarada

La tabla `[meta]` admite un campo opcional `version`:

```toml
[meta]
name = "Acme"
description = "Política corporativa"
version = "1.0.0"
```

- Formato `MAYOR.MENOR.PARCHE` (se admiten uno, dos o tres números) con un sufijo
  opcional `-algo` (`1.1.0-rc1`). Cualquier otro valor se rechaza al validar.
- Es opcional: una política sin versión sigue funcionando, pero Reins no puede avisar de
  degradaciones.
- Viaja dentro del paquete `.reins` porque forma parte de `profile.toml`.
- Quien administra la política sube la versión al publicar cambios; Reins no la
  incrementa solo.

## Historial local

Cada estado de la política se archiva en:

```text
corporate/history/<id>/
  entry.json      id, seq, version, name, created_at, reason, source, skills
  policy.toml     texto exacto de la política
  skills/<n>/     copia de corporate/skills en ese momento
```

- `<id>` = `<orden>-<versión o "sin-version">`, por ejemplo `0003-1.2.0`. El orden es
  correlativo y define cuál es la versión más reciente; `created_at` se guarda para
  mostrar la fecha.
- `reason` es `save` (edición), `import` (paquete), `restore` (restauración) o
  `snapshot` (estado previo que aún no estaba archivado).
- Se archiva **después** de cada guardado, importación o restauración. Antes de escribir,
  si el estado actual no coincide con la última entrada (por ejemplo, una política de
  0.3 sin historial), se archiva también como `snapshot`, de modo que nunca se pierde.
- No se crea una entrada si la política y las skills son idénticas a las de la última.
- El historial es local: no se exporta ni se sincroniza. No contiene secretos, igual que
  la política.
- No hay límite de entradas; borrar el historial es una operación manual fuera de Reins.

## Acciones

| Acción | CLI | Aplicación |
|---|---|---|
| Guardar desde un archivo | `reins policy save <archivo.toml>` | Editor › Guardar |
| Listar | `reins policy history` | Perfiles › Política corporativa › Historial |
| Comparar | `reins policy diff <id> [<id>]` (sin segundo id, contra la actual) | botón «Comparar con la actual» |
| Restaurar | `reins policy restore <id>` | botón «Restaurar», con confirmación |
| Exportar | `reins policy export-version <id> <archivo>` | botón «Exportar» |

- Restaurar reemplaza `corporate/policy.toml` y `corporate/skills/` por la copia y crea
  una entrada `restore`. No escribe en Claude Code ni en Codex: los cambios se aplican
  después desde «Cambios», como siempre.
- Exportar genera un `.reins` de tipo política idéntico al que se habría exportado en
  ese momento.

## Importar una versión más antigua

Antes de reemplazar la política, Reins compara la versión entrante con la activa:

- **Más antigua**: se rechaza salvo confirmación explícita (`--allow-downgrade` en el
  CLI, «Importar de todos modos» en la aplicación).
- **Igual o más nueva**, o alguna de las dos sin versión: se importa sin aviso.

La aplicación inspecciona el paquete antes de importarlo (`inspect`) para mostrar el
aviso; el CLI devuelve el rechazo con la indicación de cómo continuar.

La comparación es numérica por componentes; un sufijo `-algo` cuenta como anterior a la
misma versión sin sufijo (`1.0.0-rc1 < 1.0.0`).

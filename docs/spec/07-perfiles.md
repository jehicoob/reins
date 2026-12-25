# 07 · Perfiles, biblioteca e intercambio (0.2)

Objetivo: que configurar Reins sea **importar un perfil, activarlo y aplicar**, sin
editar archivos ni mover carpetas.

> **Sustituido en parte** por `19-perfiles-modulares.md` (implementado 2026-12-02):
> - hay varios perfiles corporativos, con uno activo;
> - todas las piezas viven en un catálogo, sin `path` hacia carpetas externas;
> - los perfiles son composiciones (esquema 2).
>
> Lo que sigue describe el esquema 1, que se migra automáticamente.

## Conceptos

| Concepto | Qué es |
|---|---|
| **Perfil** | Configuración personal completa con nombre: instrucciones, orquestador, delegación, subagentes, MCP y skills. Usa el mismo esquema que una capa (`02-perfil-harness.md`) más una tabla `[meta]`. |
| **Perfil activo** | El perfil que actúa como capa personal. Solo hay uno activo, o ninguno. |
| **Política corporativa** | Capa corporativa importada o creada por quien la administra. Siempre activa, con prioridad sobre el perfil activo y con historial de versiones. |
| **Biblioteca** | Copia interna de las skills que usan los perfiles. El usuario nunca toca estas carpetas: Reins las crea al importar. |
| **Paquete `.reins`** | Archivo para compartir un perfil o una política, con el contenido de sus skills. |

## Almacenamiento

```text
$REINS_HOME/
  settings.toml                 perfil activo
  profiles/<id>/profile.toml    un perfil por carpeta
  corporate/policy.toml         política corporativa importada
  corporate/skills/<nombre>/    skills de la política
  corporate/history/<id>/       versiones archivadas (ver 12-versionado.md)
  library/skills/<nombre>/      biblioteca personal
  state.json, backups/          sin cambios respecto a 0.1
```

`settings.toml` contiene `active_profile = "<id>"`. El `<id>` es kebab-case y se deriva
del nombre.

## Skills en un perfil

```toml
[[skills]]
name = "pytest-skill"      # se resuelve en library/skills/pytest-skill
```

El campo `path` de 0.1 pasa a ser opcional y avanzado: apunta a una carpeta externa que
Reins no copia. Sin `path`, la skill se busca en la biblioteca, o en `corporate/skills`
si viene de la política. Al aplicar, cada provider recibe un enlace a la copia de la
biblioteca, igual que en 0.1.

### Añadir una skill a la biblioteca

Orígenes admitidos: **carpeta**, **archivo `.zip`** y **URL `https://`** (un `.zip`, un
`SKILL.md` o un repositorio de GitHub, incluida una subcarpeta con `/tree/<rama>/<ruta>`).
Si el origen es un **plugin de Claude Code** (`.claude-plugin/plugin.json`), se importan
sus skills y, si se elige un perfil, sus subagentes y servidores MCP; los hooks y comandos
no se instalan. El detalle (varios plugins, vista previa, decisiones recordadas, procedencia y
actualizaciones) está en `23-importacion-segura.md`. Reins:

1. Valida que exista `SKILL.md` con `name` y `description` (capa de estructura).
2. Aplica las reglas automáticas de `scan` (capa de reglas) y, si los ajustes lo activan,
   pide la opinión de un agente (capa de revisión, solo consultiva).
3. Si algo requiere decisión, la skill queda en **cuarentena** (`library/quarantine/`)
   hasta que el usuario la apruebe, la rechace o acepte una limpieza propuesta por el agente,
   que vuelve a analizarse.
4. Si está limpia, copia el contenido a `library/skills/<name>/` y anota el origen y la
   huella SHA-256. Ante un nombre repetido con otro contenido, conserva la actual salvo que
   se pida reemplazar o importar con otro nombre.

### Ajustes de seguridad

`settings.toml` guarda los ajustes del usuario: nivel (`strict`, `standard`,
`permissive`), scripts y red sin revisión, dominios permitidos, revisión con agente y
agente revisor. La tabla `[security]` de la política corporativa fija cualquiera de ellos;
esos campos quedan bloqueados para el usuario. Las reglas críticas (ejecutables,
credenciales, comandos destructivos, ofuscación e instrucciones que manipulan al agente)
bloquean siempre.

## Paquete `.reins`

Archivo ZIP con esta estructura:

```text
manifest.toml       kind = "profile" | "policy", schema, versión de Reins, huellas
profile.toml        el perfil o la política
skills/<nombre>/    contenido de cada skill referenciada desde la biblioteca
```

Reglas de seguridad al importar:

- Solo rutas relativas sin `..` ni rutas absolutas; ni enlaces simbólicos ni ejecutables
  marcados (protección contra *zip slip*).
- Límite de tamaño total (50 MB) y de número de archivos (5 000).
- Las huellas del manifiesto deben coincidir con el contenido.
- **Nunca contiene secretos**: los MCP solo guardan el *nombre* de la variable. Al
  importar, Reins lista las variables necesarias e indica cuáles faltan en el entorno.

Las skills con `path` externo no se pueden exportar: la exportación lo avisa y ofrece
copiarlas antes a la biblioteca.

## Operaciones

| Operación | Efecto |
|---|---|
| Crear | Perfil vacío o duplicado de otro |
| Renombrar, editar | Cambia `profile.toml` (formularios o vista avanzada) |
| Activar | Cambia `active_profile`; no escribe en los providers hasta aplicar |
| Exportar | Genera un `.reins` |
| Importar perfil | Crea un perfil nuevo; nunca sobrescribe uno existente sin confirmación |
| Importar política | Reemplaza la política corporativa; avisa si la versión es más antigua y la anterior queda en el historial (`12-versionado.md`) |
| Eliminar | Solo perfiles inactivos; las skills de la biblioteca que nadie usa se pueden limpiar aparte |

Activar un perfil no aplica nada por sí solo: el flujo sigue siendo **plan → revisar →
aplicar**, con respaldo y reversión.

## Migración desde 0.1

Si existe `personal.toml` y no hay perfiles, Reins crea el perfil `personal` con su
contenido, lo activa y renombra el archivo original a `personal.toml.migrated`. Las
skills con `path` se mantienen como externas hasta que el usuario las copie a la
biblioteca. `corporate.toml`, si existe, pasa a `corporate/policy.toml`.

## Fuera de alcance

Firmar paquetes, sincronizar perfiles entre equipos, distribuir políticas desde un
servidor e instalar hooks o comandos de plugins.

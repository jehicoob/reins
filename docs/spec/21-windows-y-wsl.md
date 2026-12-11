# 21 · Windows nativo y WSL2

Estado: aprobada el 2026-12-03. La app de Windows gestiona **los dos mundos** a la vez: los
clientes instalados en Windows y los instalados en cada distribución de WSL2. No hay fase
posterior: las dos cosas forman parte de esta especificación.

## Por qué son dos mundos

| | Windows nativo | WSL2 (por distribución) |
|---|---|---|
| Clientes | `claude` (`.exe`/`.cmd`), `codex.exe` en el `PATH` de Windows | `claude` y `codex` dentro de la distribución |
| Configuración | `%USERPROFILE%\.claude`, `.codex`, `.claude.json` | `/home/<usuario>/.claude`, `.codex` en el disco de Linux |
| Carpeta de Reins | `%USERPROFILE%\.config\reins` | `~/.config/reins` dentro de la distribución |
| Enlaces | Junctions para carpetas; sin enlaces de archivo | Enlaces simbólicos de Linux |
| Scripts de hooks | Los ejecuta Windows | Scripts `sh` con permisos de Linux |

Cada mundo es un **entorno** con su propio catálogo, perfiles, corporativos, historial y estado.
Lo que se escribe en un entorno usa sus rutas y sus reglas; nunca se mezclan.

## Entornos

- `local`: la máquina donde corre la app (macOS, Linux o Windows nativo). Usa el núcleo dentro
  del proceso, como hasta ahora.
- `wsl:<distribución>` (solo en Windows): una por distribución de WSL2 instalada. La app la
  gestiona a través del **puente WSL** (abajo).
- La barra superior enseña el selector de entorno cuando hay más de uno («Windows ·
  Ubuntu (WSL)»), junto a «Reins». Cambiar de entorno recarga todo (lienzo, perfiles, catálogo,
  plan) desde ese entorno; con cambios sin guardar en la vista de pieza pide elegir («Seguir
  editando», «Descartar», «Guardar»), como al cambiar de perfil. La app recuerda el último
  entorno; si ya no existe, abre `local` y lo avisa.
- Una distribución de WSL 1 aparece en el selector desactivada («necesita WSL 2»), con el
  motivo y la orden para convertirla.
- La primera vez que se usa una distribución en la sesión, la app la prepara (instala o
  actualiza el CLI, abajo) y lo enseña: «Preparando Ubuntu…». Si falla (WSL no instalado, la
  distribución no existe, falta el binario de su arquitectura en la app), lo dice con el
  mensaje del puente y ofrece «Reintentar» y «Volver a Windows».
- Las posiciones del lienzo y los ajustes viven en el propio entorno (su carpeta de Reins). Las
  conversaciones del asistente y las preferencias de la interfaz son por entorno; el tema es de
  la ventana.
- En `local` de Windows, si un cliente no está en Windows pero sí en una distribución, Reins lo
  dice («Codex está en WSL (Ubuntu): cámbiate a ese entorno para gestionarlo», con un enlace
  para cambiar) en lugar de «no instalado».

### Comandos de la app

| Comando | Argumentos | Devuelve |
|---|---|---|
| `list_environments` | — | `[{ id, label, kind, usable, ready, error }]`: `local` («Windows», «macOS» o «Linux») y una entrada `wsl:<distro>` («Ubuntu (WSL)») por distribución |
| `env_prepare` | `env` | `{ installed }`: en WSL, instala o actualiza el CLI |
| `env_call` | `env`, `command`, `args` | Lo mismo que el comando de Tauri `command` (en `local`, el despachador dentro del proceso; en WSL, `reins rpc`) |
| `env_cancel` | `env` | Cancela las tareas de agente del entorno |
| `env_host_path` | `env`, `path` | La ruta de un archivo elegido en la ventana, vista desde el entorno |
| `env_clients` | `env` | Los clientes (`claude`, `codex`) con ejecutable en el entorno |

`reveal_path` y `open_terminal` aceptan además `env` (ausente: `local`). La interfaz no cambia
sus llamadas: `app/src/api.ts` envía cada una al entorno actual.

## Puente WSL

La app de Windows lleva dentro el binario `reins` de Linux (x86_64 y aarch64, enlazado
estáticamente) de **su misma versión**, en su directorio de recursos:
`<recursos>/wsl/reins-x86_64-linux` y `<recursos>/wsl/reins-aarch64-linux`. En desarrollo, la
variable `REINS_WSL_DIR` señala otra carpeta con esos dos nombres.

Todas las órdenes usan `wsl.exe -d <distribución> --exec …` (sin la shell por defecto de la
distribución), para que los argumentos (rutas de Windows, JSON) lleguen sin una segunda
interpretación, y se lanzan sin abrir una consola.

1. **Descubrir:** `wsl.exe --list --verbose` (UTF-16LE, o UTF-8 con `WSL_UTF8=1`) da las
   distribuciones con su estado y su versión; solo las de WSL2 se pueden gestionar. Las
   internas de Docker Desktop no se ofrecen. Sin WSL, solo existe `local`.
2. **Instalar o actualizar el CLI:** antes de usar una distribución, la app lee con un solo
   proceso `uname -m`, `$HOME` y `~/.local/share/reins/bin/reins --version`. Si falta o la
   versión no es la de la app, envía el binario de su arquitectura (`x86_64`/`amd64` o
   `aarch64`/`arm64`) por la entrada estándar a un archivo temporal de esa carpeta, le da
   permisos 0755, lo mueve a `reins` y vuelve a comprobar la versión. El CLI de WSL siempre
   tiene la versión de la app que lo usa; se comprueba una vez por sesión y distribución, y
   otra vez si una llamada se queda sin respuesta.
3. **Llamar:** cada operación es
   `wsl.exe -d <distribución> --exec /home/<usuario>/.local/share/reins/bin/reins --login-env rpc`
   con una petición JSON por la entrada estándar. `reins rpc` responde con un JSON por la salida
   estándar. Puede haber varias llamadas a la vez; las escrituras al catálogo de una misma
   distribución se hacen de una en una, como en `local`.
4. **Cancelar:** la app cierra la entrada estándar de los procesos del entorno. `reins rpc`,
   que la vigila después de leer la petición, activa la cancelación del núcleo (agentes
   incluidos) y termina.

### `--login-env`

`wsl.exe` lanza el proceso con un `PATH` mínimo, sin los `claude` o `codex` instalados con npm,
fnm o nvm. La opción global `--login-env` del CLI toma el `PATH` y las variables de la shell de
inicio del usuario (`$SHELL -ilc`, el mismo criterio que la app de macOS al abrirse desde el
Dock). Dentro de WSL quita del `PATH` las carpetas de Windows (`/mnt/…`), para no confundir los
lanzadores de npm de Windows con un cliente de la distribución. En Windows no tiene efecto. La
usan `rpc` y `--json detect` (`env_clients`).

### `reins rpc`

```text
entrada:  { "command": "<nombre>", "args": { … } }
salida:   { "ok": <valor> }  |  { "error": "<mensaje>" }
```

- Los comandos y sus argumentos son **los mismos** que los comandos de Tauri de la app (mismos
  nombres y mismas claves JSON). Un único despachador en el núcleo (`core/src/rpc.rs`) los
  implementa, y los comandos de Tauri del entorno `local` usan ese mismo despachador: no hay dos
  implementaciones.
- Comandos propios de la ventana (diálogos de archivo, mostrar en el explorador, abrir una
  terminal, leer una imagen elegida) los resuelve la app en Windows y traducen las rutas:
  - Una ruta de la distribución se muestra en el Explorador como
    `\\wsl.localhost\<distribución>\<ruta>`.
  - Un archivo o carpeta elegido con un diálogo de Windows (importar o exportar un `.reins`,
    importar skills, el archivo de variables, el de instrucciones) se traduce a la ruta de la
    distribución con `wsl.exe -d <distribución> --exec wslpath -a <ruta>`
    (`C:\Users\ana\a.reins` → `/mnt/c/Users/ana/a.reins`; una ruta
    `\\wsl.localhost\<distribución>\…` queda como su ruta de Linux). Se eligió la ruta y no el
    contenido porque sirve igual para leer, para escribir (exportar) y para carpetas, sin
    comandos nuevos en el despachador. Si la unidad no está montada en `/mnt`, el error lo dice.
  - Una imagen adjunta al asistente se lee en Windows (`image_from_path`) y llega al entorno
    como contenido (base64), nunca como ruta.
  - «Abrir en la terminal» usa `wsl.exe -d <distribución> --cd <carpeta> --exec sh -c …`, que
    arranca el agente en la shell de inicio del usuario y, al salir, deja esa shell abierta; en
    Windows Terminal (`wt.exe`) si está en el `PATH`, y si no, en una consola nueva.

## Windows nativo

- **Carpeta personal:** `USERPROFILE` (si no hay `HOME`).
- **Ejecutables:** la búsqueda en el `PATH` respeta `PATHEXT` (`.exe`, `.cmd`, `.bat`). Un `.cmd`
  o `.bat` se lanza con `cmd.exe /d /c`.
- **Skills:** se instalan como *junction* a su carpeta del catálogo (no requiere administrador).
  El plan, la deriva, «en vivo», la migración y la retirada entienden las junctions igual que los
  enlaces simbólicos.
- **Instrucciones:** sin enlaces de archivo. En Claude Code, `CLAUDE.md` importa los bloques con
  `@ruta`; en Codex, `AGENTS.md` recibe el contenido combinado (copia gestionada).
  - Si al adoptar `CLAUDE.md` o `AGENTS.md` es un enlace de archivo puesto por otra herramienta
    y lleva a las instrucciones adoptadas (mismo contenido), la adopción registra ese enlace como
    propio y el plan lo sustituye por el archivo gestionado (con respaldo), en vez de marcarlo
    como conflicto. El motivo del plan dice adónde apuntaba («sustituye el enlace registrado como
    propio (→ destino)»). Un enlace que lleva a otra cosa sigue siendo de quien lo puso (conflicto).
    Es la misma regla que en macOS y Linux cuando las instrucciones adoptadas se combinan en un
    archivo.
- **Hooks:** las rutas del catálogo van con barras de Windows y escapadas en JSON.
- **Entorno de la shell de inicio:** no aplica (es de macOS); se usa el entorno del proceso.
- **Permisos de archivos** (0600/0700): en Windows se omiten; la carpeta de usuario ya restringe
  el acceso.

## Pruebas

- La suite completa (`cargo test --workspace`) corre en macOS, Linux y Windows en la CI. Los
  agentes falsos tienen versión `sh` y versión `.cmd`.
- La cobertura mínima del 95 % se mide en Linux.
- El puente WSL se prueba con un `wsl.exe` falso (script `sh` que simula `--list --verbose` en
  UTF-16LE, `uname -m`, `wslpath` y la carpeta personal de cada distribución) que ejecuta el
  `reins` real del espacio de trabajo: descubrir, instalar, reutilizar y actualizar el CLI,
  binario ausente, distribución inexistente, llamada correcta, error, cancelación cerrando la
  entrada estándar, rutas de Windows, clientes y comandos de la ventana
  (`app/src-tauri/src/wsl_tests.rs`). `--login-env` se prueba con una shell de inicio falsa.
- La interfaz se comprueba en el WebKit del sistema con el simulador
  (`app/e2e/mock-tauri.js`, `?envs=split|errors|single`).
- Lo que solo se puede comprobar en un Windows real (WSL de verdad, WebView2, SmartScreen) va en
  una lista de comprobación manual en `docs/PRUEBAS.md`.

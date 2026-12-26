# Reins

**Español** · [English](README.en.md)

Aplicación de escritorio y CLI para **configurar y gobernar los harnesses de agentes de
IA** (Claude Code y Codex) desde perfiles: una **política corporativa**, que prevalece
siempre, y un **perfil personal activo**.

![Lienzo de Reins: el agente principal conectado con sus instrucciones, subagentes, MCP, skills y hooks](docs/img/reins.png)

> Para macOS, Windows (también con WSL2) y Linux. La especificación está en
> [`docs/spec/`](docs/spec/README.md) y los cambios en [CHANGELOG.md](CHANGELOG.md).
>
> Proyecto personal de código abierto, sin compromiso de soporte: los issues y las PR son
> bienvenidos, pero pueden tardar en atenderse.

## Instalación

Descarga el instalador de tu plataforma en
[Releases](https://github.com/jehicoob/reins/releases/latest). La app se actualiza sola con
paquetes firmados. Todavía no está firmada por Apple ni por Microsoft: la primera vez hay que
abrirla a mano ([cómo](docs/DISTRIBUCION.md#primera-instalación-sin-firma-de-plataforma)).

## Qué hace

- **Perfiles**: configuraciones con nombre (instrucciones, modelos, delegación, subagentes,
  MCP y skills). Se crean, duplican, activan, exportan e importan como paquetes `.reins`.
- **Política corporativa**: se importa y exporta igual que un perfil; siempre está activa,
  gana ante cualquier choque y puede fijar los ajustes de seguridad.
- **Versiones de la política**: cada cambio queda archivado con sus skills; se comparan,
  restauran y exportan, y Reins avisa antes de importar una versión más antigua.
- **Biblioteca de skills**: importa desde una carpeta, un `.zip`, una URL o un repositorio
  de GitHub, y también plugins de Claude Code, uno o varios a la vez. Una vista previa dice
  qué trae antes de escribir nada, y cada skill guarda su licencia y su procedencia. Reins
  copia el contenido; nadie mueve carpetas internas.
- **Versiones nuevas**: comprueba en GitHub si hay una versión más reciente de tus skills,
  enseña los cambios y protege los que hayas hecho tú.
- **Validación por capas**: estructura, reglas automáticas (scripts, red, telemetría,
  credenciales, ofuscación, comandos destructivos, manipulación del agente) y revisión
  opcional con un agente. Lo dudoso queda en **cuarentena** hasta que decidas, y el agente
  puede proponer una versión limpia. Reins recuerda lo que aceptaste, y por qué, mientras los
  archivos no cambien.
- **Edición visual**: formularios para todo; el TOML queda como vista avanzada. Los
  subagentes adoptados se leen de sus archivos nativos y los MCP muestran lo que se
  escribirá en cada cliente.
- **Explorador de archivos**: ve el contenido de skills y subagentes (árbol, Markdown
  formateado, código) y ábrelos en el explorador del sistema.
- **Lienzo**: la estructura del harness (agente principal, instrucciones, subagentes,
  skills, hooks, MCP y plugins) como grafo interactivo: mover, inspeccionar, desplegar,
  ver por capas o como lista. Solo se marcan las excepciones; «Probar» comprueba qué dice
  tener cargado cada cliente.
- **Asistente que investiga y analiza**: conversación con Claude Code o Codex; cada
  propuesta llega con su análisis (archivos que cambiarían, conflictos que resuelve o
  introduce y seguridad de las skills) y reglas configurables, que la política puede fijar.
- **Conflictos**: avisa cuando dos skills o subagentes se solapan, dos hooks se disparan en
  el mismo evento (también los que no gestiona Reins), hay MCP duplicados o una delegación
  apunta a un subagente que no existe.
- **Problemas con salida**: cada error, archivo cambiado fuera, destino ajeno, variable o programa que
  falta ofrece qué hacer. Si hay que decidir o redactar, el asistente recibe la evidencia con los
  secretos ocultos, y Reins comprueba después si quedó resuelto.
- **Herencia visible**: cada modelo y esfuerzo muestra el valor real que se usa y de dónde
  sale; la delegación se explica con un diagrama y se comprueba con una sesión real.
- **Adopción**: lee tu configuración actual de Claude Code y Codex, la reparte entre perfil
  personal y política corporativa y toma el control sin reescribir nada.
- **Variables de entorno**: detecta las que necesitan MCP y skills, avisa de las que faltan y
  guarda los valores en un archivo privado (por ejemplo, el `.env` que ya carga tu shell).
- **Programas**: avisa de los que necesitan tus MCP y hooks y no están instalados.
- **Privacidad de los clientes**: apaga la telemetría y los informes de Claude Code y Codex
  desde el perfil o la política.
- **Hooks**: gestiona los suyos en ambos clientes sin tocar los de otras herramientas.
- **Plan, aplicar y revertir**: traduce el perfil al formato de cada cliente, nunca pisa lo
  que no es suyo, detecta la deriva y guarda un respaldo antes de escribir.
- **Español e inglés**: la app, el CLI y los errores siguen el idioma del sistema o el que elijas en
  Ajustes, donde también están el tema y el tamaño de la interfaz.

Los agentes solo devuelven texto: no pueden usar herramientas ni escribir configuración.

## Uso del CLI

```bash
reins status | plan | apply | rollback        # estado, cambios, aplicar, revertir
reins profile list | create <nombre> | activate <id> | export <id> <archivo> | import <archivo>
reins policy show | save <archivo.toml> | import <archivo> [--allow-downgrade] | export <archivo> | inspect <archivo>
reins policy history | diff <id> [<id>] | restore <id> | export-version <id> <archivo>
reins problems                                # qué está mal y qué se puede hacer
reins drift take-over | forget | claim <id> [--yes]   # sin --yes, solo enseña la diferencia
reins library list | add <carpeta|zip|url> [--profile <id>] | approve <id>… [--reason <motivo>] | reject <id>
reins library add <origen> --dry-run          # vista previa; --only, --exclude y --skills-only eligen
reins library outdated | update <nombre> [--explain]   # versiones nuevas, con sus cambios o un resumen
reins library review <id>… --agent claude     # opinión del agente sobre algo en cuarentena
reins library clean <id> --agent codex        # propuesta de limpieza, con confirmación
reins settings show | set <ajuste> <valor>   # por ejemplo: set language en
reins adopt [--corporate-prefix acme-] [--set id=destino] [--apply]
reins env list | set <NOMBRE> | unset <NOMBRE> | use-file <archivo> | shell
reins assistant --agent claude "añade un subagente revisor con sonnet" [--save]
reins assistant --problem <id>       # el asistente recibe la evidencia de ese problema
reins verify --agent codex           # qué dice tener cargado el cliente frente a lo declarado
reins verify --agent claude --delegation browser-tester   # prueba real de delegación (off, codex)
echo '{"command":"list_profiles"}' | reins rpc   # una operación de la app en JSON (puente WSL)
```

Todos los comandos aceptan `--json`, y `--home <dir>` para trabajar sobre un directorio de
ensayo sin tocar la configuración real. Los datos de Reins viven en `~/.config/reins/` (o
en `$REINS_HOME`). Si existe un `personal.toml` de la 0.1, se migra solo a un perfil.

## Aplicación de escritorio

Pantallas: Resumen, Perfiles, Editor (General, Subagentes, MCP, Skills, Hooks, Variables,
Avanzado y Asistente; también edita la política corporativa), Biblioteca, Variables,
Cambios, Adopción, Configuración efectiva, Inventario y Ajustes. Para abrirla contra un directorio de ensayo, define
`REINS_SANDBOX_HOME`.

## Compilar

Requisitos: Rust (versión fijada en `rust-toolchain.toml`), Node con pnpm y las
herramientas de línea de comandos de Xcode en macOS.

```bash
cargo build -p reins-core                 # CLI en target/debug/reins
cd app && pnpm install --frozen-lockfile
pnpm tauri dev                            # aplicación en modo desarrollo
pnpm tauri build                          # aplicación empaquetada
```

## Pruebas

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && pnpm typecheck && pnpm build
```

La prueba visual y la verificación con agentes reales están en
[docs/PRUEBAS.md](docs/PRUEBAS.md). Cómo se publican las versiones, los secretos y las
actualizaciones de la app: [docs/DISTRIBUCION.md](docs/DISTRIBUCION.md).

## Relación con otros proyectos

- **NearProd**: proyecto hermano y referencia de arquitectura y lenguaje visual.
- **Instalador anterior del equipo**: sus reglas de propiedad, respaldo y reversión
  inspiran las de Reins.

Las reglas de desarrollo están en [AGENTS.md](AGENTS.md).

## Licencia

Reins se distribuye con licencia doble, a elección de quien lo use:
[MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE). Salvo que se indique lo contrario, toda
contribución enviada para su inclusión se licencia igual, sin términos adicionales.

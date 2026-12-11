# 22 · Distribución y actualizaciones

Estado: aprobada el 2026-12-03; revisada el 2026-12-11 (código abierto y endurecimiento tras la
revisión de seguridad).

## Dónde se publica

- El código es abierto (licencia `MIT OR Apache-2.0`) y vive en el repositorio **público**
  `jehicoob/reins`, que empezó con un historial nuevo: el anterior mencionaba nombres que no
  deben publicarse y tenía capturas sin revisar. Ese historial se conserva en el repositorio
  privado `jehicoob/reins-privado`, solo como archivo.
- Las versiones se publican como releases del **mismo** repositorio. El actualizador las lee
  sin autenticación. (La versión anterior de esta spec usaba un repositorio aparte,
  `jehicoob/reins-releases`, solo con releases; con el código abierto ya no hace falta.)
- La versión la decide la persona: se publica al empujar una etiqueta `vX.Y.Z` cuya versión
  coincide con la de `tauri.conf.json` y `Cargo.toml`. Reins nunca sube su propia versión.

## Plataformas y artefactos

| Plataforma | Instalación | Actualización automática |
|---|---|---|
| macOS Apple Silicon (`aarch64-apple-darwin`) | `.dmg` | `.app.tar.gz` + `.sig` |
| macOS Intel (`x86_64-apple-darwin`) | `.dmg` | `.app.tar.gz` + `.sig` |
| Windows x86_64 | instalador NSIS `.exe` y `.msi` | el instalador NSIS + `.sig` |
| Linux x86_64 | `.AppImage` y `.deb` | `.AppImage` + `.sig` (el `.deb` se actualiza a mano) |

Además, en cada release: `latest.json` (manifiesto del actualizador), los binarios del CLI de
Linux para WSL (`reins-x86_64-linux`, `reins-aarch64-linux`, estáticos), `SHA256SUMS.txt` y las
notas (`RELEASE_NOTES.md`, sacadas de la sección de esa versión del `CHANGELOG.md`).

Sin firma de plataforma por ahora: macOS pide abrir la app con clic derecho → «Abrir» la primera
vez (Gatekeeper) y Windows enseña SmartScreen («Más información» → «Ejecutar de todas formas»).
Las actualizaciones posteriores se instalan desde la app.

## Firma de las actualizaciones

- Par de claves propio del actualizador (`tauri signer generate`). La clave pública va en
  `tauri.conf.json` (`plugins.updater.pubkey`); la privada y su contraseña solo en secretos del
  *environment* `release` de GitHub (`TAURI_SIGNING_PRIVATE_KEY`,
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Nunca en el repositorio ni como secretos de todo el
  repositorio.
- El *environment* `release` solo acepta etiquetas `v*`, y solo el job que construye una etiqueta
  lo usa: un `workflow_dispatch` o una rama nunca reciben la clave y construyen sin firmar.
- La instalación de dependencias del frontend en la release no ejecuta scripts
  (`pnpm install --ignore-scripts`), igual que en la CI.
- La app solo instala una actualización con firma válida de esa clave, aunque la release se
  hubiera manipulado.

## Flujo de publicación (GitHub Actions)

`.github/workflows/release.yml`, con las salvaguardas de NearProd:

1. **Validar:** reutiliza la CI (formato, clippy, pruebas en las tres plataformas y cobertura).
2. **Construir** (matriz): cada plataforma en su runner; el job de Windows incluye los CLI de
   Linux construidos antes (dependencia entre jobs). Artefactos subidos al run.
3. **Publicar** (solo si la etiqueta es válida y la variable `REINS_PUBLISH_RELEASES` es `true`):
   descarga los artefactos del mismo run, verifica `SHA256SUMS.txt`, comprueba que la versión
   coincide con la etiqueta, compone `latest.json`, crea la release como **borrador** en el
   mismo repositorio con el `GITHUB_TOKEN` del run (permiso `contents: write` solo en ese job;
   sin tokens personales), sube todo y la publica. Nunca sobrescribe una release existente. El
   job con permisos de publicación no hace checkout ni ejecuta código del proyecto.
4. Una ejecución manual (`workflow_dispatch`) construye y valida, pero **nunca publica**.
5. Antes de publicar, el job `publish` genera un certificado de procedencia (*artifact
   attestation*, `actions/attest`) de cada archivo de la release. Se verifica con
   `gh attestation verify <archivo> -R jehicoob/reins`.
6. Ajustes del repositorio: *immutable releases* (una release publicada no cambia), rulesets que
   impiden borrar o mover las etiquetas `v*` y reescribir o borrar `main`, y acciones fijadas por
   SHA obligatorias (`sha_pinning_required`).
7. Las URL de `latest.json` apuntan al repositorio donde corre el workflow
   (`github.repository`); la app solo consulta el endpoint de `jehicoob/reins` y solo instala
   lo firmado con su clave, así que una copia (fork) no puede publicar actualizaciones para ella.

## En la app

- **Comprobación:** al abrir y cada 12 horas con la app abierta, en silencio. Endpoint:
  `https://github.com/jehicoob/reins/releases/latest/download/latest.json`.
- **Aviso:** si hay versión nueva, un aviso discreto en la barra superior («Reins 0.7.0
  disponible»). Al pulsarlo, una hoja con la versión, las notas y «Actualizar y reiniciar».
  También «Buscar actualizaciones» en el menú `⋯`, que dice «Estás al día» si no hay nada.
- **Seguridad del momento:** no se instala mientras se aplica, con cambios sin guardar en una
  pieza o con un agente en marcha; el botón explica qué falta.
- **Tras actualizar:** la app se reinicia. La migración de arranque adapta la configuración con
  respaldo, como siempre. En Windows, el CLI de cada distribución WSL se actualiza solo la
  próxima vez que se use (puente WSL, spec 21).
- **Sin conexión o error:** nunca bloquea; «Buscar actualizaciones» enseña el error.

## El comando `reins`

- Va **dentro de la app** en las tres plataformas (macOS: `Contents/MacOS/reins`; Windows y
  Linux: junto al ejecutable). Se actualiza con la app.
- Ajustes › «Comando de terminal»: «Instalar el comando `reins`».
  - macOS y Linux: enlace en `~/.local/bin/reins` al binario de la app (avisa si esa carpeta no
    está en el `PATH`).
  - Windows: añade la carpeta de la app al `PATH` del usuario (registro `HKCU\Environment`) y
    avisa de que hay que abrir una terminal nueva.
- «Quitar el comando» deshace lo anterior. Nada se hace sin pulsarlo.
- Nunca sustituye un `reins` que no haya puesto Reins (salvo un enlace roto de una copia anterior
  de la app): lo deja y explica qué es. Quitar tampoco lo toca.
- En un AppImage (montado en una carpeta temporal en cada arranque) el enlace apunta a una copia
  en `~/.local/share/reins/bin/reins`, que la app renueva cada vez que se abre.

## Notas de implementación (2026-12-03)

- `bundle.createUpdaterArtifacts` y `bundle.externalBin` solo se activan en la release
  (`app/src-tauri/tauri.release.conf.json`, pasado con `--config`): el primero hace fallar
  `tauri build` sin la clave privada y el segundo exige el CLI ya construido. Así la compilación
  y las pruebas locales no necesitan claves ni pasos previos. Los CLI de Linux entran como
  recursos (`wsl/…`) solo en el instalador de Windows (`tauri.release-windows.conf.json`).
- Si el bundler firma también el MSI o el `.deb`, `latest.json` añade `windows-x86_64-msi` y
  `linux-x86_64-deb` para que cada instalación se actualice con su mismo formato.
- Detalle de secretos, artefactos y la lista de comprobación: `docs/DISTRIBUCION.md`.

## Pruebas

- La CI construye los artefactos en un `workflow_dispatch` sin publicar.
- Pruebas unitarias del aviso de actualización (estados: al día, disponible, bloqueado, error)
  con el actualizador simulado, y de la instalación del comando en un directorio temporal.
- Lo que solo se puede comprobar con una release real (descarga, firma, reinicio) va en la lista
  de comprobación manual de `docs/PRUEBAS.md`.

# Distribución y actualizaciones

Cómo se publica Reins y cómo se actualiza la app. La especificación está en
[`spec/22-distribucion-y-actualizaciones.md`](spec/22-distribucion-y-actualizaciones.md).

## Resumen

- El código es abierto y vive en el repositorio público `jehicoob/reins`; las versiones se
  publican como releases de ese mismo repositorio.
- Se publica al empujar una etiqueta `vX.Y.Z` cuya versión coincide con la de `Cargo.toml`,
  `app/src-tauri/tauri.conf.json` y `app/package.json`. Reins nunca sube su propia versión.
- `.github/workflows/release.yml` valida (reutiliza `ci.yml`), construye las cuatro plataformas,
  compone `latest.json` y, solo si la variable `REINS_PUBLISH_RELEASES` es `true`, publica
  primero un **borrador** completo y después lo publica. Nunca sobrescribe una release ni un
  borrador que ya existan. Un `workflow_dispatch` construye y valida, pero **nunca publica**.
- La app comprueba `https://github.com/jehicoob/reins/releases/latest/download/latest.json`
  al abrir y cada 12 horas, y solo instala paquetes firmados con la clave del actualizador.

## Preparación (una sola vez)

### 1. Par de claves del actualizador

La firma del actualizador es propia de Tauri (minisign) y distinta de la firma de plataforma
(Apple, Microsoft). **El par ya está generado** (2026-12-03) en el equipo de desarrollo, fuera del
repositorio y con permisos 0600:

| Archivo | Contenido |
|---|---|
| `~/.tauri/reins.key` | Clave privada (cifrada con la contraseña) |
| `~/.tauri/reins.key.password` | Contraseña aleatoria de la clave privada |
| `~/.tauri/reins.key.pub` | Clave pública, ya copiada en `app/src-tauri/tauri.conf.json` → `plugins.updater.pubkey` |

La clave pública sí va en el repositorio: no es secreta. `scripts/release.py check
--require-pubkey` falla si vuelve a aparecer el marcador `REINS_UPDATER_PUBKEY_PENDIENTE`.

Para generar otro par (solo si se pierde este; ver el aviso de abajo):

```bash
cd app
pnpm tauri signer generate -w ~/.tauri/reins.key
```

- **Clave privada y contraseña:** solo como secretos del *environment* `release`, que únicamente
  acepta etiquetas `v*` (así un `workflow_dispatch` o una rama nunca reciben la clave). Para
  cargarlas sin que pasen por la pantalla ni por el portapapeles:

  ```bash
  gh secret set TAURI_SIGNING_PRIVATE_KEY -R jehicoob/reins --env release < ~/.tauri/reins.key
  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R jehicoob/reins --env release < ~/.tauri/reins.key.password
  ```

  Nunca en el repositorio, en `.env` (Tauri no los lee de ahí) ni en un mensaje. Guarda una copia
  de la clave privada en tu gestor de contraseñas: **si se pierde, las apps instaladas no podrán
  actualizarse** a versiones firmadas con otra clave; habría que reinstalarlas a mano.

### 2. Environment `release` y ajustes del repositorio

- *Environment* `release` con «Selected branches and tags» y una sola regla de etiqueta `v*`;
  contiene los dos secretos de firma.
- *Immutable releases* activado: una release publicada (archivos y etiqueta) no se puede cambiar.
- Rulesets: etiquetas `v*` sin borrado ni actualización (no se mueven), y `main` sin borrado ni
  *force push*.
- Actions: `sha_pinning_required` (toda acción fijada por SHA).

### 3. Variable de publicación

En el repositorio, variable de Actions `REINS_PUBLISH_RELEASES` = `true`. Sin ella, una
etiqueta construye y valida todo pero no publica (el resumen del run lo explica).

No hace falta ningún token personal: el job `publish` usa el `GITHUB_TOKEN` del run, con
`contents: write` solo en ese job. En un repositorio público, las PR de forks ejecutan la CI
sin secretos y con permisos de lectura; el workflow de releases solo se dispara con etiquetas,
que únicamente pueden empujar quienes tienen escritura.

## Publicar una versión

1. Sube la versión en `Cargo.toml` (`[workspace.package]`), `app/src-tauri/tauri.conf.json` y
   `app/package.json`, y renombra «Sin publicar» del `CHANGELOG.md` a `## X.Y.Z — AAAA-MM-DD`.
   Las notas de la release salen de esa sección (`RELEASE_NOTES.md` y `latest.json`).
2. Comprueba en local: `python3 scripts/release.py check --tag vX.Y.Z --require-pubkey`.
3. Commit, etiqueta y push de la etiqueta:

   ```bash
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

4. Sigue el run «Reins Release». Las etiquetas `v*` no se pueden mover ni borrar: si la release
   falla antes de publicarse, corrige en `main` y publica la versión siguiente (`vX.Y.Z+1`). Si
   queda un borrador a medias, bórralo a mano (`gh release delete vX.Y.Z`); el workflow nunca
   sobrescribe.

### Qué hace cada job

| Job | Permisos | Qué hace |
|---|---|---|
| `validate` | lectura | `ci.yml`: formato, clippy, pruebas en macOS, Linux y Windows, cobertura y tipado. |
| `prepare` | lectura | Pruebas de `scripts/release.py`; versión = etiqueta; clave pública real; existe la clave de firma. |
| `cli-linux` | lectura | CLI estático (musl) `reins-x86_64-linux` en `ubuntu-24.04` y `reins-aarch64-linux` en `ubuntu-24.04-arm` (nativo, sin compilación cruzada). Comprueba que es estático y su `--version`. |
| `build` | lectura; *environment* `release` solo en etiquetas | Por plataforma: construye el CLI del destino como *sidecar*, `tauri build` con `tauri.release.conf.json` (en Windows, además los CLI de Linux como recursos) y `release.py collect` con nombres estables. |
| `assemble` | lectura | `release.py assemble`: `latest.json`, `RELEASE_NOTES.md`, `build-info.json` y `SHA256SUMS.txt`. |
| `publish` | `actions: read`, `contents: write`, `id-token: write` y `attestations: write` (`GITHUB_TOKEN`) | Sin checkout: descarga los artefactos del mismo run, verifica `SHA256SUMS.txt` y los metadatos contra la etiqueta y el commit, genera el certificado de procedencia de cada archivo, crea el borrador y lo publica. |

Las acciones están fijadas por SHA y `concurrency` evita dos publicaciones de la misma ref.

### Artefactos de cada release

| Plataforma | Instalación | Actualización automática |
|---|---|---|
| macOS Apple Silicon | `Reins_X.Y.Z_aarch64.dmg` | `Reins_X.Y.Z_aarch64.app.tar.gz` + `.sig` |
| macOS Intel | `Reins_X.Y.Z_x64.dmg` | `Reins_X.Y.Z_x64.app.tar.gz` + `.sig` |
| Windows x86_64 | `Reins_X.Y.Z_x64-setup.exe` (NSIS) y `Reins_X.Y.Z_x64_en-US.msi` | el instalador NSIS + `.sig` (y el MSI + `.sig` para quien instaló con MSI) |
| Linux x86_64 | `Reins_X.Y.Z_amd64.AppImage` y `Reins_X.Y.Z_amd64.deb` | `.AppImage` + `.sig` |

Además: `reins-x86_64-linux` y `reins-aarch64-linux` (CLI estáticos para WSL), `latest.json`,
`RELEASE_NOTES.md`, `build-info.json` y `SHA256SUMS.txt`.

`latest.json` sigue el formato estático del actualizador de Tauri 2: `version`, `notes`,
`pub_date` (fecha RFC 3339 del commit) y `platforms` con `signature` (contenido del `.sig`) y
`url` para `darwin-aarch64`, `darwin-x86_64`, `windows-x86_64` y `linux-x86_64`. Si el bundler
firma también el MSI o el `.deb`, se añaden `windows-x86_64-msi` y `linux-x86_64-deb` (el
plugin busca primero `{os}-{arch}-{instalador}` y después `{os}-{arch}`). Sin firma del `.deb`,
quien lo instaló actualiza a mano: la app avisaría de la versión, pero el paquete que encontraría
es el AppImage.

## Configuración de Tauri: qué está en el repositorio y qué solo en la release

- `tauri.conf.json` (siempre): `plugins.updater` con la clave pública y el endpoint, y en Windows
  `installMode: passive` (barra de progreso del instalador, sin preguntas).
- `capabilities/default.json`: solo `updater:allow-check`, `updater:allow-download`,
  `updater:allow-install` y `process:allow-restart`.
- `tauri.release.conf.json` (solo en CI, con `--config`): `bundle.createUpdaterArtifacts: true` y
  `bundle.externalBin: ["binaries/reins"]`. Va aparte porque `createUpdaterArtifacts` hace fallar
  `tauri build` sin `TAURI_SIGNING_PRIVATE_KEY` («A public key has been found, but no private
  key») y `externalBin` exige el binario del CLI ya construido; así `cargo build`, `cargo test` y
  `tauri build` en local funcionan sin claves ni pasos previos.
- `tauri.release-windows.conf.json` (solo Windows en CI): mete los CLI de Linux como recursos en
  `wsl/reins-x86_64-linux` y `wsl/reins-aarch64-linux` (los busca el puente WSL en
  `resource_dir()/wsl/`). No usa `tauri.windows.conf.json` porque Tauri lo fusiona siempre en
  Windows y rompería la compilación de la CI normal.

## El comando `reins` dentro de la app

El CLI va como *sidecar* (`bundle.externalBin`): Tauri copia `binaries/reins-<target-triple>`
junto al ejecutable, sin el sufijo. Queda en `Reins.app/Contents/MacOS/reins` en macOS y junto a
`reins-app(.exe)` en Windows y Linux, y se actualiza con la app. En Ajustes › «Comando de
terminal» la persona lo instala o lo quita (comandos `cli_status`, `install_cli`,
`uninstall_cli`):

- macOS y Linux: enlace `~/.local/bin/reins` al binario de la app. Avisa si `~/.local/bin` no está
  en el `PATH` de la shell de inicio. Solo sustituye un enlace roto; cualquier otro `reins` se
  deja y se explica. En un AppImage (que se monta en una carpeta temporal) el enlace apunta a
  una copia en `~/.local/share/reins/bin/reins` que la app renueva cada vez que se abre.
- Windows: añade la carpeta de la app al `PATH` del usuario (`HKCU\Environment`, como
  `REG_EXPAND_SZ`, sin `setx` ni dependencias nuevas: PowerShell lee el valor sin expandir las
  `%VARIABLES%`, el nuevo valor viaja en una variable de entorno y nunca dentro del script) y
  difunde el cambio; hay que abrir una terminal nueva.

### Construir la app con el CLI en local

```bash
cargo build --release --locked -p reins-core --bin reins
mkdir -p app/src-tauri/binaries
cp target/release/reins "app/src-tauri/binaries/reins-$(rustc --print host-tuple)"   # .exe en Windows
cd app
pnpm tauri build --bundles app --config src-tauri/tauri.release.conf.json \
  --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

Sin la última `--config`, la compilación pide `TAURI_SIGNING_PRIVATE_KEY`. `app/src-tauri/binaries/`
y `app/src-tauri/wsl/` están en `.gitignore`. Un `pnpm tauri build` normal (sin estas opciones)
construye la app sin el CLI dentro; Ajustes lo dice («Esta copia de Reins no incluye el
comando»).

## Primera instalación sin firma de plataforma

Por ahora la app no está firmada por Apple ni por Microsoft; las actualizaciones posteriores sí
van firmadas con la clave del actualizador y se instalan desde la app.

- **macOS (Gatekeeper):** abre el `.dmg`, arrastra Reins a Aplicaciones y la primera vez abre
  la app con clic derecho → «Abrir» → «Abrir». Si macOS dice que «está dañada» (cuarentena de una
  descarga sin firma), en Ajustes del Sistema → Privacidad y seguridad pulsa «Abrir igualmente», o
  quita el atributo con `xattr -dr com.apple.quarantine /Applications/Reins.app`.
- **Windows (SmartScreen):** al ejecutar el instalador, «Windows protegió su PC» → «Más
  información» → «Ejecutar de todas formas».
- **Linux:** `chmod +x Reins_X.Y.Z_amd64.AppImage` y ejecútalo, o `sudo apt install ./Reins_X.Y.Z_amd64.deb`.

Verifica la descarga antes de abrirla. Lo más fuerte es el certificado de procedencia, que prueba
que el archivo salió del workflow de este repositorio (desde la versión 0.7.1):

```bash
gh attestation verify Reins_X.Y.Z_aarch64.dmg -R jehicoob/reins
```

Sin `gh`, compara la suma: `shasum -a 256 -c SHA256SUMS.txt --ignore-missing` (macOS) o
`sha256sum -c SHA256SUMS.txt --ignore-missing` (Linux).

## Lista de comprobación con una release real

Lo que no se puede probar sin publicar (las pruebas automáticas cubren el resto; ver
`docs/PRUEBAS.md`):

- [ ] Un `workflow_dispatch` termina en verde sin publicar y deja los artefactos en el run.
- [ ] La etiqueta crea primero un borrador y después la release pública; repetir la etiqueta
      falla con «La release ya existe».
- [ ] `latest.json` se descarga sin autenticación desde la URL `latest/download`.
- [ ] Instalación limpia en macOS (Apple Silicon e Intel) con Gatekeeper, en Windows con
      SmartScreen y en Linux (AppImage y `.deb`); la app arranca y migra la configuración.
- [ ] Con una versión anterior instalada: aviso «Reins X disponible» al abrir; la hoja enseña las
      notas; «Actualizar y reiniciar» descarga con progreso, instala y reinicia en la versión nueva.
- [ ] Una actualización con una firma que no corresponde a la clave pública se rechaza sin
      instalar nada.
- [ ] Sin conexión, la app no muestra nada al abrir y «Buscar actualizaciones» enseña el error.
- [ ] «Instalar el comando `reins`» en macOS, Linux (AppImage y `.deb`) y Windows; `reins
      --version` en una terminal nueva; tras actualizar la app, `reins --version` da la versión
      nueva; «Quitar el comando» lo deshace.
- [ ] En Windows, el instalador incluye `wsl/reins-x86_64-linux` y `wsl/reins-aarch64-linux`
      junto a los recursos de la app, y el puente WSL los usa.

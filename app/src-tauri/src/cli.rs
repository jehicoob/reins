//! Comando de terminal `reins` incluido en la aplicación (spec 22, «El comando `reins`»).
//!
//! La app lleva el CLI junto a su ejecutable (`bundle.externalBin` en la release): en macOS en
//! `Reins.app/Contents/MacOS/reins`, en Windows y Linux en la carpeta del ejecutable. Desde
//! Ajustes › «Comando de terminal» la persona decide ponerlo a mano en su terminal:
//!
//! - **macOS y Linux:** un enlace simbólico en `~/.local/bin/reins` al binario de la app. Así
//!   se actualiza con la app. Si la app es un AppImage (se monta en una carpeta temporal en cada
//!   arranque), el enlace apunta a una copia en `~/.local/share/reins/bin/reins` que se renueva
//!   cada vez que se abre la app.
//! - **Windows:** añade la carpeta de la app al `PATH` del usuario (`HKCU\Environment`), con
//!   PowerShell y sin `setx` (que trunca a 1024 caracteres y expande las variables).
//!
//! Nada se hace sin pulsar el botón, y nunca se sustituye un `reins` que no haya puesto Reins.

use reins_core::i18n::Text;
#[cfg(unix)]
use reins_core::i18n::pick;
use reins_core::tr;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::State;

use crate::AppState;

/// Cómo se pone el comando al alcance de la terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Enlace simbólico en `~/.local/bin/reins` (macOS y Linux).
    #[cfg_attr(not(unix), allow(dead_code))]
    Link,
    /// Carpeta de la app añadida al `PATH` del usuario (Windows).
    UserPath,
}

/// Estado del comando de terminal, tal como lo enseña Ajustes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CliStatus {
    /// La app incluye el binario `reins` junto a su ejecutable.
    pub bundled: bool,
    /// Binario al que apunta la instalación (el de la app o su copia estable en un AppImage).
    pub binary: PathBuf,
    /// El comando está instalado por Reins.
    pub installed: bool,
    /// Dónde se instala: el enlace (`~/.local/bin/reins`) o la carpeta añadida al `PATH`.
    pub location: PathBuf,
    /// Método de instalación de esta plataforma.
    pub method: Method,
    /// La carpeta del enlace está en el `PATH` de la shell de inicio (en Windows, la carpeta
    /// de la app está en el `PATH` del usuario).
    pub on_path: bool,
    /// Aviso para la persona: carpeta fuera del `PATH`, abrir una terminal nueva, etc.
    pub note: Option<String>,
    /// Hay un `reins` que no puso Reins: no se toca y se explica qué es.
    pub conflict: Option<String>,
}

/// Nombre del binario del CLI en esta plataforma.
fn binary_name() -> &'static str {
    if cfg!(windows) { "reins.exe" } else { "reins" }
}

/// Binario `reins` que la app lleva junto a su ejecutable `exe`.
pub fn bundled_binary(exe: &Path) -> PathBuf {
    exe.parent()
        .map_or_else(PathBuf::new, Path::to_path_buf)
        .join(binary_name())
}

/// Indica si `dir` aparece en una variable `PATH` (`path_var`), comparando rutas completas.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn dir_on_path(dir: &Path, path_var: Option<&OsString>) -> bool {
    path_var.is_some_and(|value| std::env::split_paths(value).any(|entry| entry == dir))
}

// ------------------------------------------------------------------ macOS y Linux

/// Rutas de la instalación con enlace (macOS y Linux).
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkLayout {
    /// Binario al que apunta el enlace.
    pub target: PathBuf,
    /// Enlace que se crea: `~/.local/bin/reins`.
    pub link: PathBuf,
    /// Solo en un AppImage: binario de la app (montado en una carpeta temporal) que se copia en
    /// `target` al instalar y al abrir la app.
    pub copy_from: Option<PathBuf>,
}

#[cfg_attr(not(unix), allow(dead_code))]
impl LinkLayout {
    /// Calcula las rutas para el directorio personal `home` y el ejecutable `exe` de la app.
    /// `appimage` indica que la app corre dentro de un AppImage (variable `APPIMAGE`).
    pub fn new(home: &Path, exe: &Path, appimage: bool) -> Self {
        let bundled = bundled_binary(exe);
        let link = home.join(".local").join("bin").join("reins");
        if appimage {
            LinkLayout {
                target: home.join(".local/share/reins/bin/reins"),
                link,
                copy_from: Some(bundled),
            }
        } else {
            LinkLayout {
                target: bundled,
                link,
                copy_from: None,
            }
        }
    }

    /// Binario que la app trae de serie (el que hay que comprobar antes de instalar).
    fn source(&self) -> &Path {
        self.copy_from.as_deref().unwrap_or(&self.target)
    }
}

/// Qué hay hoy en la ruta del enlace.
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum Existing {
    /// No hay nada.
    Nothing,
    /// El enlace de Reins, apuntando a `target`.
    Ours,
    /// Un enlace roto (por ejemplo, de una copia anterior de la app que ya no existe).
    Broken(PathBuf),
    /// Un enlace a otro binario.
    OtherLink(PathBuf),
    /// Un archivo o carpeta que no es un enlace.
    NotALink,
}

/// Examina la ruta del enlace sin seguirlo.
#[cfg_attr(not(unix), allow(dead_code))]
fn existing(layout: &LinkLayout) -> Existing {
    let Ok(meta) = std::fs::symlink_metadata(&layout.link) else {
        return Existing::Nothing;
    };
    if !meta.file_type().is_symlink() {
        return Existing::NotALink;
    }
    match std::fs::read_link(&layout.link) {
        Ok(points_to) if points_to == layout.target => Existing::Ours,
        Ok(points_to) if !layout.link.exists() => Existing::Broken(points_to),
        Ok(points_to) => Existing::OtherLink(points_to),
        // No se puede leer el enlace: se trata como ajeno para no tocarlo.
        Err(_) => Existing::NotALink,
    }
}

/// Explica un `reins` ajeno que impide instalar o quitar el comando.
#[cfg_attr(not(unix), allow(dead_code))]
fn conflict_text(layout: &LinkLayout, found: &Existing) -> Option<String> {
    let link = layout.link.display();
    match found {
        Existing::OtherLink(to) => Some(tr!(
            "Ya hay un {link} que apunta a {}. Reins no lo sustituye: quítalo o cámbialo a mano.",
            "There is already a {link} pointing to {}. Reins does not replace it: remove \
             it or change it yourself.",
            to.display()
        )),
        Existing::NotALink => Some(tr!(
            "Ya hay un archivo {link} que no es de Reins. Reins no lo sustituye: quítalo a mano.",
            "There is already a {link} file that is not from Reins. Reins does not replace \
             it: remove it yourself."
        )),
        _ => None,
    }
}

/// Estado del comando con enlace; `path_var` es el `PATH` de la shell de inicio.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn link_status(layout: &LinkLayout, path_var: Option<&OsString>) -> CliStatus {
    let found = existing(layout);
    let installed = found == Existing::Ours;
    let dir = layout.link.parent().unwrap_or(Path::new(""));
    let on_path = dir_on_path(dir, path_var);
    let note = (installed && !on_path).then(|| {
        tr!(
            "{} no está en tu PATH: añade «export PATH=\"$HOME/.local/bin:$PATH\"» al archivo de \
             inicio de tu shell y abre una terminal nueva.",
            "{} is not in your PATH: add “export PATH=\"$HOME/.local/bin:$PATH\"” to your \
             shell's startup file and open a new terminal.",
            dir.display()
        )
    });
    CliStatus {
        bundled: layout.source().is_file(),
        binary: layout.target.clone(),
        installed,
        location: layout.link.clone(),
        method: Method::Link,
        on_path,
        note,
        conflict: conflict_text(layout, &found),
    }
}

/// Mensaje cuando esta copia de la app no trae el CLI (por ejemplo, una compilación local sin
/// el binario de `bundle.externalBin`).
fn not_bundled(binary: &Path) -> String {
    tr!(
        "Esta copia de Reins no incluye el comando `reins` (falta {}). Las versiones publicadas \
         lo traen dentro de la app.",
        "This copy of Reins does not include the `reins` command ({} is missing). \
         Published versions include it inside the app.",
        binary.display()
    )
}

/// Copia el binario de un AppImage a su ruta estable si falta o es distinto.
///
/// Devuelve si ha copiado algo. La escritura es atómica y deja el archivo ejecutable.
#[cfg(unix)]
pub fn refresh_copy(layout: &LinkLayout) -> Result<bool, String> {
    use std::os::unix::fs::PermissionsExt;
    let Some(from) = &layout.copy_from else {
        return Ok(false);
    };
    let fresh = std::fs::read(from).map_err(|e| {
        tr!(
            "no se pudo leer {}: {e}",
            "could not read {}: {e}",
            from.display()
        )
    })?;
    if std::fs::read(&layout.target).is_ok_and(|current| current == fresh) {
        return Ok(false);
    }
    reins_core::fsutil::write_atomic(&layout.target, &fresh).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&layout.target, std::fs::Permissions::from_mode(0o755)).map_err(
        |e| {
            tr!(
                "no se pudo hacer ejecutable {}: {e}",
                "could not make {} executable: {e}",
                layout.target.display()
            )
        },
    )?;
    Ok(true)
}

/// Crea el enlace `~/.local/bin/reins` (y, en un AppImage, la copia estable del binario).
///
/// Es idempotente. Sustituye solo un enlace roto; cualquier otro `reins` es un conflicto.
///
/// # Errors
/// Falta el binario de la app, hay un `reins` ajeno o falla el sistema de archivos.
#[cfg(unix)]
pub fn install_link(layout: &LinkLayout) -> Result<(), String> {
    if !layout.source().is_file() {
        return Err(not_bundled(layout.source()));
    }
    let found = existing(layout);
    if let Some(conflict) = conflict_text(layout, &found) {
        return Err(conflict);
    }
    refresh_copy(layout)?;
    let dir = layout.link.parent().unwrap_or(Path::new(""));
    std::fs::create_dir_all(dir).map_err(|e| {
        tr!(
            "no se pudo crear {}: {e}",
            "could not create {}: {e}",
            dir.display()
        )
    })?;
    match found {
        Existing::Ours => Ok(()),
        Existing::Broken(_) => {
            // Se crea el enlace nuevo con otro nombre y se renombra encima: nunca queda la
            // ruta sin enlace a medias.
            let temp = dir.join(format!(".reins-link-{}", std::process::id()));
            let _ = std::fs::remove_file(&temp);
            std::os::unix::fs::symlink(&layout.target, &temp)
                .and_then(|()| std::fs::rename(&temp, &layout.link))
                .map_err(|e| {
                    tr!(
                        "no se pudo crear {}: {e}",
                        "could not create {}: {e}",
                        layout.link.display()
                    )
                })
        }
        _ => std::os::unix::fs::symlink(&layout.target, &layout.link).map_err(|e| {
            tr!(
                "no se pudo crear {}: {e}",
                "could not create {}: {e}",
                layout.link.display()
            )
        }),
    }
}

/// Quita el enlace de Reins (y la copia estable de un AppImage). Sin enlace, no hace nada.
///
/// # Errors
/// El `reins` que hay no lo puso Reins, o falla el sistema de archivos.
#[cfg(unix)]
pub fn uninstall_link(layout: &LinkLayout) -> Result<(), String> {
    let found = existing(layout);
    if let Some(conflict) = conflict_text(layout, &found) {
        return Err(conflict.replace(
            pick("no lo sustituye", "does not replace it"),
            pick("no lo quita", "does not remove it"),
        ));
    }
    if matches!(found, Existing::Ours | Existing::Broken(_)) {
        std::fs::remove_file(&layout.link).map_err(|e| {
            tr!(
                "no se pudo quitar {}: {e}",
                "could not remove {}: {e}",
                layout.link.display()
            )
        })?;
    }
    if layout.copy_from.is_some() && layout.target.is_file() {
        std::fs::remove_file(&layout.target).map_err(|e| {
            tr!(
                "no se pudo quitar {}: {e}",
                "could not remove {}: {e}",
                layout.target.display()
            )
        })?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Windows
//
// Funciones puras (se prueban en todas las plataformas) y la parte que habla con el registro
// mediante PowerShell, que solo se compila en Windows.

/// Normaliza una entrada del `PATH` de Windows para compararla: sin comillas, sin barra final
/// y sin distinguir mayúsculas (el sistema de archivos de Windows no las distingue).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn windows_key(entry: &str) -> String {
    entry
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

/// Indica si la carpeta `dir` está en el valor `path` (separado por `;`).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn windows_path_has(path: &str, dir: &str) -> bool {
    let key = windows_key(dir);
    path.split(';').any(|entry| windows_key(entry) == key)
}

/// Valor del `PATH` con `dir` añadida al final, o `None` si ya estaba.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn windows_path_with(path: &str, dir: &str) -> Option<String> {
    if windows_path_has(path, dir) {
        return None;
    }
    let base = path.trim_end_matches(';');
    Some(if base.is_empty() {
        dir.to_string()
    } else {
        format!("{base};{dir}")
    })
}

/// Valor del `PATH` sin ninguna aparición de `dir`, o `None` si no estaba. Conserva el resto
/// de entradas tal cual (incluidas las que usan `%VARIABLES%`).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn windows_path_without(path: &str, dir: &str) -> Option<String> {
    if !windows_path_has(path, dir) {
        return None;
    }
    let key = windows_key(dir);
    let kept: Vec<&str> = path
        .split(';')
        .filter(|entry| !entry.trim().is_empty() && windows_key(entry) != key)
        .collect();
    Some(kept.join(";"))
}

/// Lee el `PATH` del usuario tal cual está en el registro, sin expandir `%VARIABLES%`.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
const READ_USER_PATH: &str = "$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment'); \
if ($k) { [Console]::Out.Write($k.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)) }";

/// Escribe el `PATH` del usuario desde la variable `REINS_USER_PATH` (nunca se interpola en el
/// script) como `REG_EXPAND_SZ`, y avisa al sistema del cambio: fijar y borrar una variable con
/// `[Environment]::SetEnvironmentVariable(..., 'User')` difunde `WM_SETTINGCHANGE`, de modo que
/// las terminales que se abran después ya ven el `PATH` nuevo.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
const WRITE_USER_PATH: &str = "$k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment'); \
$k.SetValue('Path', $env:REINS_USER_PATH, [Microsoft.Win32.RegistryValueKind]::ExpandString); $k.Close(); \
[Environment]::SetEnvironmentVariable('REINS_PATH_REFRESH', '1', 'User'); \
[Environment]::SetEnvironmentVariable('REINS_PATH_REFRESH', $null, 'User')";

/// Aviso tras añadir la carpeta al `PATH` del usuario.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
const NEW_TERMINAL: Text = Text::new(
    "Abre una terminal nueva para usar reins: las que ya estaban abiertas conservan el PATH anterior.",
    "Open a new terminal to use reins: the ones already open keep the previous \
     PATH.",
);

/// Estado del comando en Windows a partir del `PATH` del usuario (`user_path`).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn windows_status(exe: &Path, user_path: &str) -> CliStatus {
    let binary = bundled_binary(exe);
    let dir = exe.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let installed = windows_path_has(user_path, &dir.to_string_lossy());
    CliStatus {
        bundled: binary.is_file(),
        binary,
        installed,
        location: dir,
        method: Method::UserPath,
        on_path: installed,
        note: installed.then(|| NEW_TERMINAL.get().to_string()),
        conflict: None,
    }
}

/// Ejecuta un script de PowerShell sin perfil ni ventana y devuelve su salida estándar.
#[cfg(windows)]
fn powershell(script: &str, user_path: Option<&str>) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW`: no abre una consola encima de la app.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW);
    if let Some(value) = user_path {
        command.env("REINS_USER_PATH", value);
    }
    let output = command.output().map_err(|e| {
        tr!(
            "no se pudo ejecutar PowerShell: {e}",
            "could not run PowerShell: {e}"
        )
    })?;
    if !output.status.success() {
        return Err(tr!(
            "PowerShell no pudo cambiar el PATH del usuario: {}",
            "PowerShell could not change the user's PATH: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Lee el `PATH` del usuario del registro.
#[cfg(windows)]
fn read_user_path() -> Result<String, String> {
    powershell(READ_USER_PATH, None)
}

// ------------------------------------------------------------------ comandos de la ventana

/// Ejecutable de la app en curso.
fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| {
        tr!(
            "no se pudo localizar la aplicación: {e}",
            "could not locate the application: {e}"
        )
    })
}

/// Rutas de la instalación con enlace para la app en curso.
#[cfg(unix)]
fn current_layout(state: &AppState) -> Result<LinkLayout, String> {
    let appimage = std::env::var_os("APPIMAGE").is_some();
    Ok(LinkLayout::new(
        &state.paths.home,
        &current_exe()?,
        appimage,
    ))
}

/// `PATH` de la shell de inicio (el que tendrá la terminal), o el del proceso si no se conoce.
#[cfg(unix)]
fn shell_path(state: &AppState) -> Option<OsString> {
    state
        .paths
        .search_path
        .clone()
        .or_else(|| std::env::var_os("PATH"))
}

/// Estado del comando de terminal en esta plataforma.
fn status_now(state: &AppState) -> Result<CliStatus, String> {
    #[cfg(unix)]
    {
        Ok(link_status(
            &current_layout(state)?,
            shell_path(state).as_ref(),
        ))
    }
    #[cfg(windows)]
    {
        let _ = state;
        Ok(windows_status(&current_exe()?, &read_user_path()?))
    }
}

/// Estado del comando `reins` en la terminal (Ajustes › «Comando de terminal»).
#[tauri::command]
pub async fn cli_status(state: State<'_, AppState>) -> Result<CliStatus, String> {
    status_now(&state)
}

/// Instala el comando `reins` en la terminal y devuelve el estado resultante.
#[tauri::command]
pub async fn install_cli(state: State<'_, AppState>) -> Result<CliStatus, String> {
    #[cfg(unix)]
    install_link(&current_layout(&state)?)?;
    #[cfg(windows)]
    {
        let exe = current_exe()?;
        let binary = bundled_binary(&exe);
        if !binary.is_file() {
            return Err(not_bundled(&binary));
        }
        let dir = exe.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        if let Some(next) = windows_path_with(&read_user_path()?, &dir.to_string_lossy()) {
            powershell(WRITE_USER_PATH, Some(&next))?;
        }
    }
    status_now(&state)
}

/// Quita el comando `reins` de la terminal y devuelve el estado resultante.
#[tauri::command]
pub async fn uninstall_cli(state: State<'_, AppState>) -> Result<CliStatus, String> {
    #[cfg(unix)]
    uninstall_link(&current_layout(&state)?)?;
    #[cfg(windows)]
    {
        let exe = current_exe()?;
        let dir = exe.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        if let Some(next) = windows_path_without(&read_user_path()?, &dir.to_string_lossy()) {
            powershell(WRITE_USER_PATH, Some(&next))?;
        }
    }
    status_now(&state)
}

/// Al abrir la app dentro de un AppImage, renueva la copia estable del CLI si el comando está
/// instalado (así se actualiza con la app). Un fallo solo se avisa.
#[cfg(unix)]
pub fn refresh_on_start(home: &Path) {
    if std::env::var_os("APPIMAGE").is_none() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let layout = LinkLayout::new(home, &exe, true);
    if existing(&layout) == Existing::Ours
        && let Err(err) = refresh_copy(&layout)
    {
        eprintln!(
            "{}",
            tr!(
                "aviso: no se pudo renovar el comando reins: {err}",
                "warning: could not refresh the reins command: {err}"
            )
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_binary_sits_next_to_the_executable() {
        let exe = Path::new("/Applications/Reins.app/Contents/MacOS/reins-app");
        assert_eq!(
            bundled_binary(exe),
            Path::new("/Applications/Reins.app/Contents/MacOS").join(binary_name())
        );
        assert_eq!(bundled_binary(Path::new("")), PathBuf::from(binary_name()));
    }

    #[test]
    fn dir_on_path_compares_whole_entries() {
        let path = std::env::join_paths(["/usr/bin", "/home/ana/.local/bin"]).unwrap();
        assert!(dir_on_path(Path::new("/home/ana/.local/bin"), Some(&path)));
        assert!(!dir_on_path(Path::new("/home/ana/.local"), Some(&path)));
        assert!(!dir_on_path(Path::new("/usr/bin"), None));
    }

    #[test]
    fn windows_path_adds_once_and_removes_every_copy() {
        let dir = r"C:\Users\Ana\AppData\Local\Reins";
        assert_eq!(windows_path_with("", dir).as_deref(), Some(dir));
        assert_eq!(
            windows_path_with(r"%USERPROFILE%\bin;", dir).as_deref(),
            Some(r"%USERPROFILE%\bin;C:\Users\Ana\AppData\Local\Reins")
        );
        // Ya está (con otras mayúsculas, comillas o barra final): no se duplica.
        assert_eq!(
            windows_path_with(r#"C:\x;"c:\users\ana\appdata\local\reins\""#, dir),
            None
        );
        assert!(windows_path_has(
            r"C:\x;C:\Users\Ana\AppData\Local\Reins\",
            dir
        ));
        assert!(!windows_path_has(r"C:\Users\Ana\AppData\Local\Reins2", dir));

        let path = r"%USERPROFILE%\bin;C:\Users\Ana\AppData\Local\Reins;;C:\tools;c:\users\ana\appdata\local\reins\";
        assert_eq!(
            windows_path_without(path, dir).as_deref(),
            Some(r"%USERPROFILE%\bin;C:\tools")
        );
        assert_eq!(windows_path_without(r"C:\tools", dir), None);
    }

    #[test]
    fn powershell_scripts_never_interpolate_the_value() {
        // El valor viaja en una variable de entorno: los scripts son constantes.
        assert!(WRITE_USER_PATH.contains("$env:REINS_USER_PATH"));
        assert!(WRITE_USER_PATH.contains("ExpandString"));
        assert!(WRITE_USER_PATH.contains("SetEnvironmentVariable"));
        assert!(READ_USER_PATH.contains("DoNotExpandEnvironmentNames"));
        assert!(!WRITE_USER_PATH.contains("setx"));
    }

    #[test]
    fn windows_status_reads_the_user_path() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("reins-app.exe");
        let shown = dir.path().to_string_lossy().into_owned();
        let status = windows_status(&exe, &format!(r"C:\tools;{shown}"));
        assert!(status.installed && status.on_path);
        assert_eq!(status.method, Method::UserPath);
        assert_eq!(status.location, dir.path());
        assert_eq!(status.note.as_deref(), Some(NEW_TERMINAL.get()));
        assert!(!status.bundled);

        std::fs::write(bundled_binary(&exe), b"bin").unwrap();
        let status = windows_status(&exe, r"C:\tools");
        assert!(!status.installed && status.bundled && status.note.is_none());
    }

    #[test]
    fn layout_points_the_link_at_the_app_or_at_a_stable_copy() {
        let home = Path::new("/home/ana");
        let exe = Path::new("/opt/reins/reins-app");
        let plain = LinkLayout::new(home, exe, false);
        assert_eq!(plain.link, home.join(".local/bin/reins"));
        assert_eq!(plain.target, Path::new("/opt/reins").join(binary_name()));
        assert_eq!(plain.copy_from, None);

        let image = LinkLayout::new(home, Path::new("/tmp/.mount_x/usr/bin/reins-app"), true);
        assert_eq!(image.target, home.join(".local/share/reins/bin/reins"));
        assert_eq!(
            image.copy_from.as_deref(),
            Some(
                Path::new("/tmp/.mount_x/usr/bin")
                    .join(binary_name())
                    .as_path()
            )
        );
    }

    #[test]
    fn not_bundled_names_the_missing_file() {
        let text = not_bundled(Path::new("/x/reins"));
        assert!(text.contains("/x/reins") && text.contains("no incluye"));
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::{PermissionsExt, symlink};

        /// App falsa con su CLI dentro de un directorio personal temporal.
        fn app(home: &Path, appimage: bool) -> LinkLayout {
            let exe = home.join("app/reins-app");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(bundled_binary(&exe), b"#!/bin/sh\necho reins\n").unwrap();
            LinkLayout::new(home, &exe, appimage)
        }

        #[test]
        fn install_and_uninstall_the_link() {
            let home = tempfile::tempdir().unwrap();
            let layout = app(home.path(), false);
            let before = link_status(&layout, None);
            assert!(before.bundled && !before.installed && before.conflict.is_none());

            install_link(&layout).unwrap();
            // Idempotente.
            install_link(&layout).unwrap();
            assert_eq!(std::fs::read_link(&layout.link).unwrap(), layout.target);
            let bin_dir = std::env::join_paths([home.path().join(".local/bin")]).unwrap();
            let status = link_status(&layout, Some(&bin_dir));
            assert!(status.installed && status.on_path && status.note.is_none());
            assert_eq!(status.method, Method::Link);
            // Fuera del PATH: se avisa de cómo añadirlo.
            let status = link_status(&layout, Some(&OsString::from("/usr/bin")));
            assert!(status.installed && !status.on_path);
            assert!(status.note.unwrap().contains(".local/bin:$PATH"));

            uninstall_link(&layout).unwrap();
            assert!(std::fs::symlink_metadata(&layout.link).is_err());
            // Sin enlace, quitar no hace nada.
            uninstall_link(&layout).unwrap();
            assert!(
                layout.target.is_file(),
                "nunca se borra el binario de la app"
            );
        }

        #[test]
        fn never_replaces_a_foreign_reins() {
            let home = tempfile::tempdir().unwrap();
            let layout = app(home.path(), false);
            std::fs::create_dir_all(layout.link.parent().unwrap()).unwrap();

            std::fs::write(&layout.link, b"otro").unwrap();
            let err = install_link(&layout).unwrap_err();
            assert!(err.contains("no lo sustituye"), "{err}");
            assert!(uninstall_link(&layout).unwrap_err().contains("no lo quita"));
            assert!(link_status(&layout, None).conflict.is_some());
            assert_eq!(std::fs::read(&layout.link).unwrap(), b"otro");

            std::fs::remove_file(&layout.link).unwrap();
            let other = home.path().join("other-reins");
            std::fs::write(&other, b"x").unwrap();
            symlink(&other, &layout.link).unwrap();
            let err = install_link(&layout).unwrap_err();
            assert!(err.contains("other-reins"), "{err}");
            assert_eq!(std::fs::read_link(&layout.link).unwrap(), other);
        }

        #[test]
        fn replaces_a_broken_link_from_an_old_copy() {
            let home = tempfile::tempdir().unwrap();
            let layout = app(home.path(), false);
            std::fs::create_dir_all(layout.link.parent().unwrap()).unwrap();
            symlink(home.path().join("gone/reins"), &layout.link).unwrap();
            assert!(link_status(&layout, None).conflict.is_none());

            install_link(&layout).unwrap();
            assert_eq!(std::fs::read_link(&layout.link).unwrap(), layout.target);

            // Un enlace roto también se puede quitar.
            std::fs::remove_file(&layout.link).unwrap();
            symlink(home.path().join("gone/reins"), &layout.link).unwrap();
            uninstall_link(&layout).unwrap();
            assert!(std::fs::symlink_metadata(&layout.link).is_err());
        }

        #[test]
        fn refuses_without_the_bundled_binary() {
            let home = tempfile::tempdir().unwrap();
            let layout = LinkLayout::new(home.path(), &home.path().join("reins-app"), false);
            assert!(!link_status(&layout, None).bundled);
            assert!(install_link(&layout).unwrap_err().contains("no incluye"));
            assert!(std::fs::symlink_metadata(&layout.link).is_err());
        }

        #[test]
        fn appimage_links_a_stable_copy_that_follows_the_app() {
            let home = tempfile::tempdir().unwrap();
            let layout = app(home.path(), true);
            install_link(&layout).unwrap();
            assert_eq!(std::fs::read_link(&layout.link).unwrap(), layout.target);
            let mode = std::fs::metadata(&layout.target)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
            // Igual que el de la app: no se vuelve a copiar.
            assert!(!refresh_copy(&layout).unwrap());

            // La app se actualiza: la copia se renueva al abrirla.
            std::fs::write(layout.copy_from.as_ref().unwrap(), b"nuevo").unwrap();
            assert!(refresh_copy(&layout).unwrap());
            assert_eq!(std::fs::read(&layout.target).unwrap(), b"nuevo");

            uninstall_link(&layout).unwrap();
            assert!(!layout.target.exists() && std::fs::symlink_metadata(&layout.link).is_err());
            // Sin copia de AppImage no hay nada que renovar.
            assert!(!refresh_copy(&app(home.path(), false)).unwrap());
        }

        #[test]
        fn refresh_copy_reports_a_missing_source() {
            let home = tempfile::tempdir().unwrap();
            let layout = LinkLayout::new(home.path(), &home.path().join("x/reins-app"), true);
            assert!(
                refresh_copy(&layout)
                    .unwrap_err()
                    .contains("no se pudo leer")
            );
        }
    }
}

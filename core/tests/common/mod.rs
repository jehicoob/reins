//! Ayudantes comunes de las pruebas de integración: ejecutables falsos con la forma de script
//! de cada sistema y un `PATH` controlado (`docs/spec/21-windows-y-wsl.md`, «Pruebas»).
//!
//! Un agente falso tiene dos versiones: un script `sh` (macOS y Linux) y un `.cmd` (Windows).
//! La prueba escribe las dos; solo se usa la del sistema en el que corre. Los `.cmd` nombran
//! las órdenes externas con su ruta completa: el agente puede recibir un `PATH` que solo
//! contiene la carpeta de agentes falsos.

// Cada archivo de pruebas usa solo una parte de los ayudantes.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// `more` de Windows con ruta completa: descarta la entrada estándar (`more > nul`).
pub const MORE: &str = r"%SystemRoot%\System32\more.com";

/// `findstr` de Windows con ruta completa: `findstr "^"` copia la entrada estándar.
pub const FINDSTR: &str = r"%SystemRoot%\System32\findstr.exe";

/// Ruta del ejecutable falso `name` en `dir`: `dir/name` en Unix y `dir/name.cmd` en Windows.
pub fn fake_bin_path(dir: &Path, name: &str) -> PathBuf {
    if cfg!(windows) {
        dir.join(format!("{name}.cmd"))
    } else {
        dir.join(name)
    }
}

/// Escribe el ejecutable falso `name` en `dir` y devuelve su ruta.
///
/// En Unix es `dir/name`, un script `sh` con `sh` como cuerpo (tras `#!/bin/sh`) y permisos
/// `0755`. En Windows es `dir/name.cmd`, con `cmd` como cuerpo (tras `@echo off`); la
/// búsqueda en el `PATH` lo encuentra por `PATHEXT`.
pub fn fake_bin(dir: &Path, name: &str, sh: &str, cmd: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = cmd;
        let path = fake_bin_path(dir, name);
        std::fs::write(&path, format!("#!/bin/sh\n{sh}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    #[cfg(windows)]
    {
        let _ = sh;
        let path = fake_bin_path(dir, name);
        let body = format!("@echo off\n{cmd}\n").replace('\n', "\r\n");
        std::fs::write(&path, body).unwrap();
        path
    }
}

/// Agente falso que descarta la entrada estándar y escribe el contenido de `answer`.
pub fn answering_bin(dir: &Path, name: &str, answer: &Path) -> PathBuf {
    let file = answer.display();
    fake_bin(
        dir,
        name,
        &format!("/bin/cat > /dev/null\n/bin/cat '{file}'"),
        &format!("{MORE} > nul\ntype \"{file}\""),
    )
}

/// Agente falso de Claude Code y Codex para el CLI y la biblioteca.
///
/// Responde a `--version`, a `mcp list` (si existe `<fake>/mcp.txt`) y, para el resto,
/// descarta la entrada y escribe `<fake>/<name>.out`. Con `<fake>/<name>.fail` termina con
/// el código 3 y un mensaje de error.
pub fn scripted_agent(bin: &Path, fake: &Path, name: &str) -> PathBuf {
    let mcp = fake.join("mcp.txt");
    let fail = fake.join(format!("{name}.fail"));
    let out = fake.join(format!("{name}.out"));
    let (mcp, fail, out) = (mcp.display(), fail.display(), out.display());
    let sh = format!(
        "if [ \"$1\" = \"--version\" ]; then echo \"9.9.9 ({name} falso)\"; exit 0; fi\n\
         if [ \"$1\" = \"mcp\" ]; then\n\
           if [ -f \"{mcp}\" ]; then /bin/cat \"{mcp}\"; exit 0; fi\n\
           exit 1\n\
         fi\n\
         /bin/cat > /dev/null\n\
         if [ -f \"{fail}\" ]; then echo \"fallo simulado\" >&2; exit 3; fi\n\
         /bin/cat \"{out}\""
    );
    let cmd = format!(
        "if \"%~1\"==\"--version\" goto version\n\
         if \"%~1\"==\"mcp\" goto mcp\n\
         {MORE} > nul\n\
         if exist \"{fail}\" goto fail\n\
         type \"{out}\"\n\
         exit /b 0\n\
         :version\n\
         echo 9.9.9 ({name} falso)\n\
         exit /b 0\n\
         :mcp\n\
         if not exist \"{mcp}\" exit /b 1\n\
         type \"{mcp}\"\n\
         exit /b 0\n\
         :fail\n\
         echo fallo simulado 1>&2\n\
         exit /b 3"
    );
    fake_bin(bin, name, &sh, &cmd)
}

/// `PATH` para lanzar procesos de prueba: `bin` primero y, después, solo las carpetas del
/// sistema imprescindibles (`/usr/bin:/bin` en Unix; `System32` en Windows), nunca el `PATH`
/// del usuario, donde podrían estar los `claude` o `codex` reales.
pub fn test_path(bin: &Path) -> OsString {
    #[cfg(unix)]
    let system = vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")];
    #[cfg(windows)]
    let system = {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
        vec![PathBuf::from(&root).join("System32"), PathBuf::from(root)]
    };
    std::env::join_paths(std::iter::once(bin.to_path_buf()).chain(system)).unwrap()
}

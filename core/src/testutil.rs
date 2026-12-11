//! Ayudantes comunes de las pruebas unitarias: ejecutables falsos con la forma de script de
//! cada sistema (`docs/spec/21-windows-y-wsl.md`, «Pruebas»).
//!
//! Un agente falso tiene dos versiones: un script `sh` (macOS y Linux) y un `.cmd` (Windows).
//! La prueba escribe las dos; solo se usa la del sistema en el que corre. Los `.cmd` nombran
//! las órdenes externas con su ruta completa ([`MORE`], [`FINDSTR`], [`PING`]): el agente
//! puede recibir un `PATH` que solo contiene la carpeta de agentes falsos.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

/// `more` de Windows con ruta completa: descarta la entrada estándar (`more > nul`).
pub const MORE: &str = r"%SystemRoot%\System32\more.com";

/// `findstr` de Windows con ruta completa: `findstr "^"` copia la entrada estándar.
pub const FINDSTR: &str = r"%SystemRoot%\System32\findstr.exe";

/// `ping` de Windows con ruta completa: `ping -n 6 127.0.0.1` espera unos cinco segundos.
pub const PING: &str = r"%SystemRoot%\System32\PING.EXE";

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
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{sh}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    #[cfg(windows)]
    {
        let _ = sh;
        let path = dir.join(format!("{name}.cmd"));
        let body = format!("@echo off\n{cmd}\n").replace('\n', "\r\n");
        std::fs::write(&path, body).unwrap();
        path
    }
}

/// Agente falso que descarta la entrada estándar y escribe el contenido de `answer` (un
/// archivo que la prueba puede cambiar entre llamadas). Leer la respuesta de un archivo evita
/// escapar JSON en `sh` y en `cmd`.
pub fn answering_bin(dir: &Path, name: &str, answer: &Path) -> PathBuf {
    let file = answer.display();
    fake_bin(
        dir,
        name,
        &format!("/bin/cat > /dev/null\n/bin/cat '{file}'"),
        &format!("{MORE} > nul\ntype \"{file}\""),
    )
}

/// Como [`answering_bin`], pero guarda la entrada estándar en `received` (en `cmd`, con
/// `findstr "^"`, que copia los bytes de cada línea).
pub fn capturing_bin(dir: &Path, name: &str, received: &Path, answer: &Path) -> PathBuf {
    let (input, file) = (received.display(), answer.display());
    fake_bin(
        dir,
        name,
        &format!("/bin/cat > '{input}'\n/bin/cat '{file}'"),
        &format!("{FINDSTR} \"^\" > \"{input}\"\ntype \"{file}\""),
    )
}

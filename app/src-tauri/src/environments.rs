//! Entornos (spec 21, «Entornos»): `local` (la máquina de la app, con el núcleo dentro del
//! proceso) y, solo en Windows, `wsl:<distribución>` por cada distribución de WSL2, a través
//! del puente ([`crate::wsl`]).
//!
//! Comandos que expone a la interfaz (`app/src/env.ts`):
//!
//! - `list_environments` → `[{ id, label, kind, usable, ready, error }]`.
//! - `env_prepare({ env })` → `{ installed }`: instala o actualiza el CLI de la distribución.
//! - `env_call({ env, command, args })` → el mismo valor que el comando de Tauri `command`.
//! - `env_cancel({ env })`: cancela las tareas de agente en curso del entorno.
//! - `env_host_path({ env, path })` → la ruta de un archivo elegido en Windows vista desde el
//!   entorno.
//! - `env_clients({ env })` → los clientes (`claude`, `codex`) instalados en el entorno.

use reins_core::i18n::pick;
use reins_core::tr;
use serde_json::{Value, json};
use tauri::State;

use crate::wsl::Bridge;
use crate::{AppState, dispatch};

/// Entorno de una petición, ya interpretado.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// La máquina de la app.
    Local,
    /// Una distribución de WSL.
    Wsl(String),
}

/// Nombre visible del sistema `os` (un valor de `std::env::consts::OS`).
pub fn local_label(os: &str) -> &'static str {
    match os {
        "windows" => "Windows",
        "macos" => "macOS",
        _ => "Linux",
    }
}

impl Target {
    /// Interpreta el identificador de un entorno.
    ///
    /// # Errors
    /// Se niega si no es `local` ni `wsl:<distribución>`, si el nombre de la distribución no es
    /// válido o si la app no ofrece WSL (fuera de Windows).
    pub fn parse(bridge: &Bridge, id: &str) -> Result<Target, String> {
        if id == "local" {
            return Ok(Target::Local);
        }
        let Some(distro) = id.strip_prefix("wsl:") else {
            return Err(tr!(
                "entorno desconocido: «{id}»",
                "unknown environment: “{id}”"
            ));
        };
        crate::wsl::check_distro(distro)?;
        if !bridge.enabled() {
            return Err(pick(
                "los entornos de WSL solo existen en la app de Windows",
                "WSL environments only exist in the Windows app",
            )
            .into());
        }
        Ok(Target::Wsl(distro.to_string()))
    }
}

/// Lista de entornos: `local` y una entrada por distribución de WSL (vacía fuera de Windows o
/// si WSL no está instalado).
///
/// Cada entrada es `{ id, label, kind, usable, ready, error }`: `id` es `local` o
/// `wsl:<distro>`; `label`, «Windows», «macOS», «Linux» o «Ubuntu (WSL)»; `kind`, `local` o
/// `wsl`; `usable`, si Reins la puede gestionar (no, en WSL 1); `ready`, si se puede usar sin
/// preparar nada (en WSL, el CLI ya está comprobado en esta sesión), y `error`, por qué no se
/// puede usar (WSL 1) o el último error al prepararla.
pub fn environments(bridge: &Bridge) -> Vec<Value> {
    let mut list = vec![json!({
        "id": "local",
        "label": local_label(std::env::consts::OS),
        "kind": "local",
        "usable": true,
        "ready": true,
        "error": null,
    })];
    // Sin WSL (o si no responde) solo existe `local`: no es un error que haya que enseñar.
    for distro in bridge.distros().unwrap_or_default() {
        let (ready, error) = if distro.version == 2 {
            bridge.readiness(&distro.name)
        } else {
            (
                false,
                Some(tr!(
                    "{0} usa WSL 1 y Reins necesita WSL 2. Conviértela con «wsl --set-version {0} 2».",
                    "{0} uses WSL 1 and Reins needs WSL 2. Convert it with “wsl --set-version {0} \
                     2”.",
                    distro.name
                )),
            )
        };
        list.push(json!({
            "id": format!("wsl:{}", distro.name),
            "label": format!("{} (WSL)", distro.name),
            "kind": "wsl",
            "usable": distro.version == 2,
            "ready": ready,
            "error": error,
        }));
    }
    list
}

/// Ejecuta trabajo bloqueante del puente fuera del hilo de la interfaz.
async fn bridge_task<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| {
            tr!(
                "la tarea terminó de forma inesperada: {e}",
                "the task ended unexpectedly: {e}"
            )
        })?
}

/// Entornos disponibles.
#[tauri::command]
pub async fn list_environments(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    let bridge = state.bridge.clone();
    bridge_task(move || Ok(environments(&bridge))).await
}

/// Prepara un entorno: en WSL, instala o actualiza el CLI. Devuelve `{ installed }`.
#[tauri::command]
pub async fn env_prepare(state: State<'_, AppState>, env: String) -> Result<Value, String> {
    match Target::parse(&state.bridge, &env)? {
        Target::Local => Ok(json!({ "installed": false })),
        Target::Wsl(distro) => {
            let bridge = state.bridge.clone();
            let installed = bridge_task(move || bridge.prepare(&distro)).await?;
            Ok(json!({ "installed": installed }))
        }
    }
}

/// Ejecuta un comando del despachador en el entorno `env`, con los mismos argumentos que su
/// comando de Tauri. En WSL, las escrituras al catálogo de una misma distribución se
/// serializan, como en `local`.
#[tauri::command]
pub async fn env_call(
    state: State<'_, AppState>,
    env: String,
    command: String,
    args: Option<Value>,
) -> Result<Value, String> {
    let args = args.unwrap_or(Value::Null);
    match Target::parse(&state.bridge, &env)? {
        Target::Local => dispatch(&state, &command, args).await,
        Target::Wsl(distro) => {
            let bridge = state.bridge.clone();
            bridge_task(move || {
                if reins_core::rpc::writes_catalog(&command) {
                    let lock = bridge.catalog_lock(&distro);
                    let _guard = lock
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    bridge.call(&distro, &command, args)
                } else {
                    bridge.call(&distro, &command, args)
                }
            })
            .await
        }
    }
}

/// Cancela las tareas de agente en curso del entorno.
#[tauri::command]
pub fn env_cancel(state: State<'_, AppState>, env: String) -> Result<(), String> {
    match Target::parse(&state.bridge, &env)? {
        Target::Local => state.cancel.cancel(),
        Target::Wsl(distro) => {
            state.bridge.cancel(&distro);
        }
    }
    Ok(())
}

/// Ruta de un archivo elegido en la ventana, vista desde el entorno (en WSL, con `wslpath`).
#[tauri::command]
pub async fn env_host_path(
    state: State<'_, AppState>,
    env: String,
    path: String,
) -> Result<String, String> {
    match Target::parse(&state.bridge, &env)? {
        Target::Local => Ok(path),
        Target::Wsl(distro) => {
            let bridge = state.bridge.clone();
            bridge_task(move || bridge.host_path(&distro, &path)).await
        }
    }
}

/// Clientes con ejecutable en el entorno (`claude`, `codex`).
#[tauri::command]
pub async fn env_clients(state: State<'_, AppState>, env: String) -> Result<Vec<Value>, String> {
    let detections = match Target::parse(&state.bridge, &env)? {
        Target::Local => {
            let paths = state.paths.clone();
            bridge_task(move || {
                serde_json::to_value(reins_core::detect::detect(&paths)).map_err(|e| e.to_string())
            })
            .await?
            .as_array()
            .cloned()
            .unwrap_or_default()
        }
        Target::Wsl(distro) => {
            let bridge = state.bridge.clone();
            bridge_task(move || bridge.detections(&distro)).await?
        }
    };
    Ok(detections
        .into_iter()
        .filter(|d| d["binary"].is_string())
        .filter_map(|d| d.get("provider").cloned())
        .collect())
}

//! Aplicación de escritorio de Reins.
//!
//! Expone las funciones de `reins_core` como comandos Tauri. No contiene lógica propia:
//! cada comando delega en el despachador del núcleo (`reins_core::rpc`), el mismo que
//! atiende `reins rpc` en las distribuciones de WSL; solo los comandos propios de la ventana
//! (mostrar en el explorador, abrir una terminal, leer una imagen elegida, cancelar y el
//! comando de terminal `reins`, en [`cli`]) se resuelven aquí.
//!
//! Para ensayar sin tocar la configuración real, define `REINS_SANDBOX_HOME` con un
//! directorio personal alternativo antes de abrir la aplicación.

// En Windows, evita abrir una consola junto a la ventana en compilaciones de release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use reins_core::i18n::pick;
use reins_core::tr;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use reins_core::agent::Cancel;
use reins_core::layer::Provider;
use reins_core::{Paths, browse, profile, rpc};
use serde_json::Value;
use tauri::State;
use tauri::ipc::{InvokeBody, Request};

mod cli;
mod environments;
mod wsl;

/// Estado de la aplicación: rutas y señal para cancelar la tarea de agente en curso.
struct AppState {
    paths: Paths,
    cancel: Cancel,
    /// Serializa las escrituras al catálogo y a las composiciones: dos guardados simultáneos
    /// (doble invocación desde la interfaz) nunca se intercalan ni se pisan.
    catalog_lock: std::sync::Arc<std::sync::Mutex<()>>,
    /// Puente con las distribuciones de WSL (entornos `wsl:<distro>`, spec 21).
    bridge: Arc<wsl::Bridge>,
}

impl AppState {
    /// Ejecuta `work` con el catálogo bloqueado para otras escrituras de la app.
    fn exclusive<T>(
        lock: &std::sync::Mutex<()>,
        work: impl FnOnce() -> reins_core::Result<T>,
    ) -> reins_core::Result<T> {
        // Un pánico anterior envenena el mutex, pero el catálogo sigue siendo coherente (cada
        // escritura es atómica): se recupera el guardia y se continúa.
        let _guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work()
    }
}

/// Convierte el error del núcleo en un texto que la interfaz puede mostrar.
fn message(err: reins_core::Error) -> String {
    err.to_string()
}

/// Ejecuta trabajo bloqueante (disco, red, agentes) fuera del hilo de la interfaz.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> reins_core::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| {
            tr!(
                "la tarea terminó de forma inesperada: {e}",
                "the task ended unexpectedly: {e}"
            )
        })?
        .map_err(message)
}

// ------------------------------------------------------------------ comandos del despachador

/// Lee el cuerpo de la invocación como el objeto JSON de argumentos.
fn json_args(request: &Request<'_>) -> Result<Value, String> {
    match request.body() {
        InvokeBody::Json(args) => Ok(args.clone()),
        InvokeBody::Raw(_) => Err(pick(
            "los argumentos deben llegar como JSON",
            "arguments must arrive as JSON",
        )
        .into()),
    }
}

/// Ejecuta `command` con el despachador del núcleo ([`rpc::dispatch`]), fuera del hilo de la
/// interfaz.
///
/// Antes de una tarea cancelable reinicia la señal compartida (la que activa
/// `cancel_agent`), y las escrituras al catálogo se hacen con el cerrojo de la aplicación.
async fn dispatch(state: &AppState, command: &str, args: Value) -> Result<Value, String> {
    if rpc::is_cancellable(command) {
        state.cancel.reset();
    }
    let paths = state.paths.clone();
    let cancel = state.cancel.clone();
    let lock = state.catalog_lock.clone();
    let command = command.to_owned();
    blocking(move || {
        let run = || rpc::dispatch(&paths, &cancel, &command, args);
        if rpc::writes_catalog(&command) {
            AppState::exclusive(&lock, run)
        } else {
            run()
        }
    })
    .await
}

/// Declara un comando de Tauri por cada nombre: todos reciben los argumentos tal cual los
/// envía la interfaz (`app/src/api.ts`) y delegan en [`dispatch`]. Así el entorno `local` y
/// `reins rpc` (puente WSL) comparten la única implementación del núcleo (`core/src/rpc.rs`).
macro_rules! rpc_commands {
    ($($name:ident),* $(,)?) => {$(
        #[doc = concat!("Comando `", stringify!($name), "` del despachador del núcleo.")]
        #[tauri::command]
        async fn $name(state: State<'_, AppState>, request: Request<'_>) -> Result<Value, String> {
            let args = json_args(&request)?;
            dispatch(&state, stringify!($name), args).await
        }
    )*};
}

rpc_commands![
    get_status,
    get_plan,
    apply_plan,
    take_over_drift,
    claim_unmanaged,
    forget_managed,
    compare_target,
    get_problems,
    check_problems,
    set_instructions_file,
    explain_update,
    reviewer_choice,
    assistant_evidence,
    rollback_last,
    list_profiles,
    get_profile,
    save_profile,
    save_profile_text,
    save_assistant_changes,
    create_policy,
    validate_layer,
    create_profile,
    delete_profile,
    activate_profile,
    export_profile,
    import_bundle,
    inspect_bundle,
    policy_history,
    policy_diff,
    restore_policy,
    export_policy_version,
    get_policy,
    export_policy,
    browse_tree,
    browse_preview,
    skill_location,
    quarantine_location,
    convert_native_agent,
    suggested_models,
    mcp_preview,
    library_index,
    import_skills,
    approve_quarantined,
    reject_quarantined,
    review_quarantined,
    propose_cleanup,
    accept_cleanup,
    discard_cleanup,
    remove_skill,
    outdated_skills,
    update_skill,
    get_security,
    set_security,
    get_language,
    set_language,
    propose_profile,
    chat_profile,
    verify_provider,
    verify_delegation,
    native_defaults,
    instructions_preview,
    get_canvas,
    save_canvas,
    clear_canvas,
    analyze_proposal,
    hook_script,
    parse_layer,
    list_corporates,
    activate_corporate,
    create_corporate,
    delete_corporate,
    edit_composition,
    piece_overlap,
    copy_to_corporate_catalog,
    remove_from_profile,
    read_piece,
    piece_fields,
    patch_piece_text,
    set_piece_body,
    save_piece,
    catalog_index,
    env_status,
    env_set,
    env_unset,
    env_use_file,
    discover,
    adopt_config,
];

// ------------------------------------------------------------------ comandos de la ventana
//
// No están en el despachador (`rpc::WINDOW_COMMANDS`): solo tienen sentido en la ventana
// que los pide.

/// Lanza una orden de la ventana sin esperar a que termine (Explorador, terminal).
fn launch(mut command: std::process::Command, what: &str) -> Result<(), String> {
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| tr!("no se pudo abrir {what}: {e}", "could not open {what}: {e}"))
}

/// Entorno de un comando de la ventana (`local` si no se indica).
fn window_target(state: &AppState, env: Option<&str>) -> Result<environments::Target, String> {
    environments::Target::parse(&state.bridge, env.unwrap_or("local"))
}

/// Muestra una ruta en el explorador de archivos. Con `env` de WSL, la ruta es de la
/// distribución y se abre en el Explorador de Windows (`\\wsl.localhost\<distro>\…`).
#[tauri::command]
async fn reveal_path(
    state: State<'_, AppState>,
    path: PathBuf,
    env: Option<String>,
) -> Result<(), String> {
    match window_target(&state, env.as_deref())? {
        environments::Target::Local => blocking(move || browse::reveal(&path)).await,
        environments::Target::Wsl(distro) => launch(
            state
                .bridge
                .reveal_command(&distro, &path.to_string_lossy()),
            pick("el Explorador", "File Explorer"),
        ),
    }
}

/// Abre documentación oficial en el navegador de la ventana. Solo las direcciones que ofrece el
/// núcleo: la interfaz no puede abrir otra.
#[tauri::command]
async fn open_docs(url: String) -> Result<(), String> {
    blocking(move || browse::open_docs(&url)).await
}

/// Abre una terminal del sistema en `dir` con el agente. Con `env` de WSL, la abre dentro de
/// la distribución (`wsl.exe -d <distro> --cd <dir>`; en Windows Terminal si está instalado).
#[tauri::command]
async fn open_terminal(
    state: State<'_, AppState>,
    agent: Provider,
    dir: PathBuf,
    env: Option<String>,
) -> Result<(), String> {
    match window_target(&state, env.as_deref())? {
        environments::Target::Local => {
            let paths = state.paths.clone();
            blocking(move || reins_core::terminal::open(&paths, agent, &dir)).await
        }
        environments::Target::Wsl(distro) => {
            let wt = wsl::windows_terminal(std::env::var_os("PATH").as_deref());
            launch(
                state.bridge.terminal_command(
                    &distro,
                    agent.id(),
                    &dir.to_string_lossy(),
                    wt.as_deref(),
                ),
                pick("la terminal", "the terminal"),
            )
        }
    }
}

/// Lee una imagen de disco (elegida con el diálogo) para adjuntarla a un mensaje.
#[tauri::command]
async fn image_from_path(path: PathBuf) -> Result<reins_core::media::Image, String> {
    blocking(move || reins_core::media::from_path(&path)).await
}

/// Cancela la tarea de agente en curso (revisión, limpieza o asistente).
#[tauri::command]
fn cancel_agent(state: State<'_, AppState>) {
    state.cancel.cancel();
}

/// Resuelve las rutas: el directorio de ensayo (`REINS_SANDBOX_HOME`) si se indicó y no
/// está vacío, o las del sistema.
///
/// Recibe el valor de la variable en lugar de leerla para poder probarla sin modificar el
/// entorno del proceso.
fn resolve_paths(sandbox_home: Option<OsString>) -> Option<Paths> {
    match sandbox_home.filter(|v| !v.is_empty()) {
        Some(home) => Some(Paths::for_home(&PathBuf::from(home))),
        None => Paths::from_env(),
    }
}

/// Migraciones de arranque: la configuración heredada y el esquema 2 (catálogo y
/// composiciones, una sola vez y con respaldo). Un fallo solo se avisa: la aplicación
/// arranca igualmente para que se pueda revisar el estado.
fn migrate_on_start(paths: &Paths) {
    match profile::migrate_legacy(paths) {
        Ok(done) => done
            .iter()
            .for_each(|d| eprintln!("{}", tr!("migrado: {d}", "migrated: {d}"))),
        Err(err) => eprintln!(
            "{}",
            tr!(
                "aviso: no se pudo migrar la configuración anterior: {err}",
                "warning: could not migrate the previous configuration: {err}"
            )
        ),
    }
    if let Err(err) = reins_core::migrate::ensure(paths) {
        eprintln!(
            "{}",
            tr!(
                "No se pudo migrar al catálogo: {err}",
                "Could not migrate to the catalog: {err}"
            )
        );
    }
}

/// Registra el estado y todos los comandos en un constructor de Tauri.
///
/// Es genérica sobre el runtime para que `main` (ventana real) y las pruebas (runtime
/// simulado de `tauri::test`) compartan exactamente la misma configuración.
fn register<R: tauri::Runtime>(builder: tauri::Builder<R>, paths: Paths) -> tauri::Builder<R> {
    register_with(builder, paths, wsl::Bridge::system())
}

/// Como [`register`], con un puente WSL concreto (en las pruebas, uno con un `wsl.exe` falso).
fn register_with<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
    paths: Paths,
    bridge: wsl::Bridge,
) -> tauri::Builder<R> {
    with_commands(builder.manage(AppState {
        paths,
        cancel: Cancel::default(),
        catalog_lock: std::sync::Arc::default(),
        bridge: Arc::new(bridge),
    }))
}

/// Añade la lista de comandos que la interfaz puede invocar (ver `app/src/api.ts`).
///
/// Separada de [`register`] para que las pruebas comprueben el contrato con la interfaz
/// (cada comando existe y valida sus argumentos) también sin estado.
fn with_commands<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.invoke_handler(tauri::generate_handler![
        get_status,
        get_plan,
        apply_plan,
        rollback_last,
        take_over_drift,
        claim_unmanaged,
        forget_managed,
        compare_target,
        get_problems,
        check_problems,
        set_instructions_file,
        explain_update,
        reviewer_choice,
        assistant_evidence,
        open_docs,
        list_profiles,
        get_profile,
        save_profile,
        save_profile_text,
        validate_layer,
        create_profile,
        delete_profile,
        activate_profile,
        export_profile,
        import_bundle,
        inspect_bundle,
        policy_history,
        policy_diff,
        restore_policy,
        export_policy_version,
        get_policy,
        export_policy,
        library_index,
        import_skills,
        approve_quarantined,
        reject_quarantined,
        review_quarantined,
        save_assistant_changes,
        list_corporates,
        activate_corporate,
        create_corporate,
        delete_corporate,
        catalog_index,
        edit_composition,
        piece_overlap,
        copy_to_corporate_catalog,
        remove_from_profile,
        read_piece,
        piece_fields,
        patch_piece_text,
        set_piece_body,
        save_piece,
        propose_cleanup,
        accept_cleanup,
        discard_cleanup,
        remove_skill,
        outdated_skills,
        update_skill,
        get_security,
        set_security,
        get_language,
        set_language,
        propose_profile,
        cancel_agent,
        create_policy,
        env_status,
        env_set,
        env_unset,
        env_use_file,
        discover,
        adopt_config,
        browse_tree,
        browse_preview,
        reveal_path,
        skill_location,
        quarantine_location,
        convert_native_agent,
        suggested_models,
        mcp_preview,
        chat_profile,
        verify_provider,
        open_terminal,
        hook_script,
        parse_layer,
        verify_delegation,
        native_defaults,
        instructions_preview,
        image_from_path,
        get_canvas,
        save_canvas,
        clear_canvas,
        analyze_proposal,
        environments::list_environments,
        environments::env_prepare,
        environments::env_call,
        environments::env_cancel,
        environments::env_host_path,
        environments::env_clients,
        cli::cli_status,
        cli::install_cli,
        cli::uninstall_cli
    ])
}

fn main() {
    reins_core::i18n::init(None);
    let Some(paths) = resolve_paths(std::env::var_os("REINS_SANDBOX_HOME")) else {
        eprintln!(
            "{}",
            tr!(
                "error: no se pudo determinar el directorio personal ($HOME)",
                "error: could not determine the home directory ($HOME)"
            )
        );
        std::process::exit(1);
    };
    // Desde el Dock, launchd da un PATH mínimo y ninguna variable de la shell: se toma el
    // entorno de la shell de inicio para encontrar `claude` y `codex` y para que sus MCP
    // reciban sus tokens (spec 01, «Detección de clientes»).
    // En Windows no aplica: se usa el entorno del proceso (spec 21).
    #[cfg(unix)]
    let paths = {
        let mut paths = paths;
        let launch = reins_core::detect::app_launch_env(&paths.home);
        paths.search_path = launch.search_path;
        paths.shell_env = launch.shell;
        paths
    };
    reins_core::i18n::init(Some(&paths));
    migrate_on_start(&paths);
    #[cfg(unix)]
    cli::refresh_on_start(&paths.home);
    // Actualizador (spec 22): comprueba `latest.json` de las releases públicas y solo instala
    // paquetes firmados con la clave de `plugins.updater.pubkey`; `process` reinicia la app.
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            use tauri::Manager;
            // Binarios de Linux para el puente WSL: `<recursos>/wsl/reins-<arch>-linux`, o la
            // carpeta de `REINS_WSL_DIR` en desarrollo.
            let dir = std::env::var_os(wsl::RESOURCES_OVERRIDE)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| app.path().resource_dir().ok().map(|d| d.join("wsl")));
            if let Some(dir) = dir {
                app.state::<AppState>().bridge.set_resources(dir);
            }
            Ok(())
        });
    if let Err(err) = register(builder, paths).run(tauri::generate_context!()) {
        eprintln!(
            "{}",
            tr!(
                "error al iniciar la aplicación: {err}",
                "error starting the application: {err}"
            )
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
mod wsl_tests;

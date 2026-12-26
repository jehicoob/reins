//! CLI `reins`: fachada fina sobre `reins_core`.
//!
//! Cada subcomando llama a una función del núcleo y muestra el resultado como texto o,
//! con `--json`, como JSON para scripts y para la aplicación.

use reins_core::i18n::pick;
use reins_core::tr;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use reins_core::agent::Cancel;
use reins_core::i18n;
use reins_core::layer::{Provider, SecurityLevel};
use reins_core::library::{ImportAction, ImportOptions, ImportSource, OnConflict, Scope};
use reins_core::plan::{OpKind, Plan};
use reins_core::scan::FindingGroup;
use reins_core::updates::{Mode, UpdateState};
use reins_core::validate::{Finding, Level};
use reins_core::{Paths, Result};
use reins_core::{bundle, history, library, profile, settings};

mod help;

// Todo lo que se imprime puede citar contenido ajeno (nombres, notas, diferencias): los
// caracteres con los que un terminal borraría u ocultaría texto salen escritos a la vista.
macro_rules! println {
    () => { std::println!() };
    ($($arg:tt)*) => { std::println!("{}", reins_core::scan::visible(&format!($($arg)*))) };
}
macro_rules! eprintln {
    ($($arg:tt)*) => { std::eprintln!("{}", reins_core::scan::visible(&format!($($arg)*))) };
}

/// Configura y gobierna los harnesses de agentes (Claude Code, Codex) desde capas
/// corporativa y personal.
#[derive(Parser)]
#[command(name = "reins", version)]
struct Cli {
    /// Directorio personal alternativo (ignora REINS_HOME, CLAUDE_CONFIG_DIR y CODEX_HOME).
    /// Útil para ensayar sin tocar la configuración real.
    #[arg(long, global = true, value_name = "DIR")]
    home: Option<PathBuf>,

    /// Salida en JSON.
    #[arg(long, global = true)]
    json: bool,

    /// Busca los clientes con el entorno de la shell de inicio del usuario (`$SHELL -ilc`),
    /// como si se abrieran desde una terminal. Lo usa el puente WSL (spec 21): `wsl.exe`
    /// lanza el proceso con un `PATH` mínimo y sin los `claude` o `codex` instalados con
    /// npm, fnm o nvm. En Windows no tiene efecto.
    #[arg(long, global = true)]
    login_env: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Detecta Claude Code y Codex: binario, versión y carpeta de configuración.
    Detect,
    /// Muestra inventario, configuración efectiva y validación.
    Status,
    /// Calcula los cambios sin escribir nada.
    Plan,
    /// Aplica los cambios con respaldo previo.
    Apply {
        /// No pide confirmación.
        #[arg(long)]
        yes: bool,
    },
    /// Deshace la última aplicación.
    Rollback {
        /// No pide confirmación.
        #[arg(long)]
        yes: bool,
    },
    /// Valida un archivo de capa sin aplicarlo.
    Validate {
        /// Archivo a validar; por defecto, el perfil activo.
        file: Option<PathBuf>,
    },
    /// Gestiona perfiles personales.
    #[command(subcommand)]
    Profile(ProfileCmd),
    /// Gestiona la política corporativa.
    #[command(subcommand)]
    Policy(PolicyCmd),
    /// Gestiona la biblioteca de skills y la cuarentena.
    #[command(subcommand)]
    Library(LibraryCmd),
    /// Muestra o cambia los ajustes: seguridad e idioma.
    #[command(subcommand)]
    Settings(SettingsCmd),
    /// Gestiona las variables de entorno que necesita la configuración (nunca muestra valores).
    #[command(subcommand)]
    Env(EnvCmd),
    /// Adopta la configuración que ya tienen Claude Code y Codex.
    Adopt {
        /// Prefijo de los nombres que se proponen como corporativos (por ejemplo `acme-`).
        #[arg(long)]
        corporate_prefix: Option<String>,
        /// Nombre de la política si hay que crearla.
        #[arg(long)]
        policy_name: Option<String>,
        /// Perfil existente donde guardar lo personal (por defecto se crea «Personal»).
        #[arg(long)]
        profile: Option<String>,
        /// Cambia el destino de un elemento: `id=personal|corporate|ignore` (repetible).
        #[arg(long = "set", value_name = "ID=DESTINO")]
        decisions: Vec<String>,
        /// Adopta de verdad; sin esta opción solo muestra lo que encontró.
        #[arg(long)]
        apply: bool,
    },
    /// Lista los conflictos entre piezas (skills que se solapan, hooks que se pisan…).
    Conflicts,
    /// Lista las piezas del catálogo (personal o del corporativo activo).
    Catalog {
        /// Catálogo del corporativo activo en lugar del personal.
        #[arg(long)]
        corporate: bool,
    },
    /// Migra al catálogo y a las composiciones (esquema 2), una sola vez y con respaldo.
    /// Ocurre solo al cargar; esta orden lo hace explícito y muestra el informe.
    Migrate,
    /// Habla con el asistente sobre un perfil (o la política con `--profile @policy`):
    /// responde, propone un cambio y muestra su análisis (archivos, conflictos y seguridad).
    Assistant {
        /// Agente: claude o codex.
        #[arg(long, value_parser = parse_provider)]
        agent: Provider,
        /// Perfil a modificar (`@policy` para la política); por defecto, el activo.
        #[arg(long)]
        profile: Option<String>,
        /// Permite leer enlaces y buscar en la web (solo lectura).
        #[arg(long)]
        web: bool,
        /// Skill de la biblioteca o de la cuarentena para que el agente la lea (repetible).
        #[arg(long = "skill")]
        skills: Vec<String>,
        /// Guarda la propuesta si es válida.
        #[arg(long)]
        save: bool,
        /// Problema que hay que resolver, con su id de `reins problems` (repetible). Reins reúne
        /// la evidencia y oculta los secretos.
        #[arg(long = "problem", value_name = "ID")]
        problems: Vec<String>,
        /// Qué quieres cambiar o preguntar, en lenguaje natural. Con `--problem` es opcional.
        #[arg(required_unless_present = "problems")]
        request: Option<String>,
    },
    /// Lista los problemas de la configuración activa y qué se puede hacer con cada uno. Termina
    /// con 2 si alguno impide aplicar.
    Problems,
    /// Decide qué hacer con un archivo que cambió fuera de Reins o que ya existía.
    #[command(subcommand)]
    Drift(DriftCmd),
    /// Atiende una operación del despachador (puente WSL, spec 21): lee una petición JSON
    /// `{"command": "…", "args": {…}}` de la entrada estándar y escribe `{"ok": …}` o
    /// `{"error": "…"}` en una línea. Cerrar la entrada estándar cancela los agentes en curso.
    /// Termina con 0 salvo si la petición es ilegible (2).
    Rpc,
    /// Pregunta al agente qué skills, subagentes y MCP tiene cargados y lo compara con lo
    /// declarado (verificado, no cargado o ajeno).
    Verify {
        /// Agente: claude o codex.
        #[arg(long, value_parser = parse_provider)]
        agent: Provider,
        /// Prueba real de delegación: nombre de un subagente, `codex` (Claude → Codex) u
        /// `off` (comprueba que no pueda delegar). Usa una sesión de verdad y tiene coste.
        #[arg(long)]
        delegation: Option<String>,
    },
}

#[derive(Subcommand)]
enum DriftCmd {
    /// Sustituye (o quita) el cambio externo por la versión de Reins al aplicar, con respaldo.
    TakeOver {
        /// Destino, como aparece en `reins problems`.
        id: String,
        /// No pide confirmación; sin esta opción enseña antes la diferencia.
        #[arg(long)]
        yes: bool,
    },
    /// Deja de gestionar un archivo que ya no está en la configuración, sin tocarlo.
    Forget {
        /// Destino, como aparece en `reins problems`.
        id: String,
        /// No pide confirmación.
        #[arg(long)]
        yes: bool,
    },
    /// Usa la versión de Reins donde ya existía algo que no gestionaba, con respaldo.
    Claim {
        /// Destino, como aparece en `reins problems`.
        id: String,
        /// No pide confirmación; sin esta opción enseña antes la diferencia.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// Lista los perfiles.
    List,
    /// Muestra un perfil en TOML.
    Show {
        /// Identificador.
        id: String,
    },
    /// Crea un perfil vacío o como copia de otro.
    Create {
        /// Nombre visible.
        name: String,
        /// Perfil del que copiar.
        #[arg(long)]
        from: Option<String>,
    },
    /// Activa un perfil (no aplica nada hasta `reins apply`).
    Activate {
        /// Identificador.
        id: String,
    },
    /// Deja sin perfil activo.
    Deactivate,
    /// Elimina un perfil inactivo.
    Delete {
        /// Identificador.
        id: String,
    },
    /// Exporta un perfil a un paquete `.reins`.
    Export {
        /// Identificador.
        id: String,
        /// Archivo de salida.
        file: PathBuf,
    },
    /// Importa un paquete `.reins` (perfil o política).
    Import {
        /// Archivo `.reins`.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum PolicyCmd {
    /// Lista los perfiles corporativos.
    List,
    /// Crea un perfil corporativo vacío y lo activa.
    Create {
        /// Nombre visible.
        name: String,
    },
    /// Activa un perfil corporativo (no aplica nada hasta `reins apply`).
    Activate {
        /// Identificador.
        id: String,
    },
    /// Deja sin corporativo activo.
    Deactivate,
    /// Elimina un perfil corporativo inactivo.
    Delete {
        /// Identificador.
        id: String,
    },
    /// Muestra la política corporativa activa.
    Show,
    /// Exporta la política a un paquete `.reins`.
    Export {
        /// Archivo de salida.
        file: PathBuf,
    },
    /// Importa una política desde un paquete `.reins`.
    Import {
        /// Archivo `.reins`.
        file: PathBuf,
        /// Acepta una versión anterior a la activa.
        #[arg(long)]
        allow_downgrade: bool,
    },
    /// Reemplaza la política por el contenido de un archivo TOML (valida y archiva).
    Save {
        /// Archivo TOML con la política completa.
        file: PathBuf,
    },
    /// Lee un paquete sin importarlo: tipo, versión y si sería una degradación.
    Inspect {
        /// Archivo `.reins`.
        file: PathBuf,
    },
    /// Lista las versiones archivadas de la política.
    History,
    /// Compara una versión con otra o, sin segunda, con la política actual.
    Diff {
        /// Versión de partida.
        from: String,
        /// Versión de llegada (por defecto, la actual).
        to: Option<String>,
    },
    /// Restaura una versión archivada (después revisa y aplica con `plan` y `apply`).
    Restore {
        /// Versión que se restaura.
        id: String,
    },
    /// Exporta una versión archivada a un paquete `.reins`.
    ExportVersion {
        /// Versión que se exporta.
        id: String,
        /// Archivo de salida.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum LibraryCmd {
    /// Lista las skills y la cuarentena.
    List,
    /// Importa skills o un plugin desde una carpeta, un .zip o una URL https.
    Add {
        /// Carpeta, archivo .zip o URL (incluido un repositorio de GitHub).
        source: String,
        /// Perfil al que añadir lo importado.
        #[arg(long)]
        profile: Option<String>,
        /// Reemplaza una skill existente con el mismo nombre.
        #[arg(long)]
        replace: bool,
        /// Nombre nuevo (si se importa una única skill).
        #[arg(long)]
        rename: Option<String>,
        /// Importa a la biblioteca corporativa y añade a la política.
        #[arg(long)]
        corporate: bool,
        /// Muestra qué pasaría con cada skill, sin escribir nada.
        #[arg(long)]
        dry_run: bool,
        /// Importa solo estas skills, por nombre o carpeta (separadas por comas o repetido).
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Deja fuera estas skills, por nombre o carpeta.
        #[arg(long, value_delimiter = ',')]
        exclude: Vec<String>,
        /// No añade los subagentes ni los MCP de los plugins.
        #[arg(long)]
        skills_only: bool,
    },
    /// Comprueba qué skills importadas de GitHub tienen una versión nueva.
    Outdated,
    /// Muestra los cambios de la versión nueva de una skill y la instala si se confirma.
    Update {
        /// Nombre de la skill.
        name: String,
        /// La busca en la biblioteca corporativa.
        #[arg(long)]
        corporate: bool,
        /// Instala sin preguntar.
        #[arg(long)]
        yes: bool,
        /// Acepta perder los cambios propios.
        #[arg(long)]
        discard_local: bool,
        /// Pide a un agente un resumen de lo que cambia y sus riesgos; no instala nada.
        #[arg(long, conflicts_with_all = ["yes", "discard_local"])]
        explain: bool,
        /// Agente del resumen; por defecto, el revisor de los ajustes.
        #[arg(long, value_parser = parse_provider, requires = "explain")]
        agent: Option<Provider>,
    },
    /// Aprueba uno o varios elementos en cuarentena.
    Approve {
        /// Identificadores de la cuarentena.
        #[arg(required = true)]
        ids: Vec<String>,
        /// Motivo, que se guarda con la decisión.
        #[arg(long)]
        reason: Option<String>,
        /// Reemplaza una skill existente con el mismo nombre.
        #[arg(long)]
        replace: bool,
    },
    /// Rechaza y borra un elemento en cuarentena.
    Reject {
        /// Identificador de la cuarentena.
        id: String,
    },
    /// Pide a un agente que revise uno o varios elementos en cuarentena, uno por uno.
    Review {
        /// Identificadores de la cuarentena.
        #[arg(required = true)]
        ids: Vec<String>,
        /// Agente: claude o codex; por defecto, el revisor de los ajustes.
        #[arg(long, value_parser = parse_provider)]
        agent: Option<Provider>,
    },
    /// Pide a un agente una versión limpia y la aplica si se confirma.
    Clean {
        /// Identificador de la cuarentena.
        id: String,
        /// Agente: claude o codex.
        #[arg(long, value_parser = parse_provider)]
        agent: Provider,
        /// Qué quieres quitar o cambiar.
        #[arg(long, default_value = "")]
        goal: String,
        /// Aplica la propuesta sin preguntar.
        #[arg(long)]
        yes: bool,
    },
    /// Elimina una skill personal que nadie usa.
    Remove {
        /// Nombre de la skill.
        name: String,
    },
}

#[derive(Subcommand)]
enum EnvCmd {
    /// Lista las variables necesarias y si están definidas.
    List,
    /// Guarda el valor de una variable; se lee de la entrada estándar.
    Set {
        /// Nombre de la variable.
        name: String,
    },
    /// Quita una variable del almacén.
    Unset {
        /// Nombre de la variable.
        name: String,
    },
    /// Usa un archivo `.env` existente como almacén.
    UseFile {
        /// Archivo `.env` con permisos 0600.
        file: PathBuf,
    },
    /// Muestra la línea que debe cargar tu shell.
    Shell,
}

#[derive(Subcommand)]
enum SettingsCmd {
    /// Muestra la seguridad efectiva, qué fija la política y el idioma.
    Show,
    /// Cambia un ajuste: level, allow_scripts, allow_network, allowed_domains, agent_review, reviewer, language.
    Set {
        /// Nombre del ajuste.
        key: String,
        /// Valor (true/false, strict/standard/permissive, claude/codex, dominios separados por comas o es/en/system).
        value: String,
    },
}

/// Convierte el texto `claude` o `codex` en un provider.
fn parse_provider(value: &str) -> std::result::Result<Provider, String> {
    match value {
        "claude" => Ok(Provider::Claude),
        "codex" => Ok(Provider::Codex),
        other => Err(tr!(
            "agente desconocido: {other} (usa claude o codex)",
            "unknown agent: {other} (use claude or codex)"
        )),
    }
}

fn main() -> ExitCode {
    reins_core::i18n::init(Paths::from_env().as_ref());
    let matches = help::localized(Cli::command()).get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|err| err.exit());
    let mut paths = match &cli.home {
        Some(home) => Paths::for_home(home),
        None => match Paths::from_env() {
            Some(paths) => paths,
            None => {
                eprintln!(
                    "{}",
                    tr!(
                        "error: no se pudo determinar el directorio personal ($HOME)",
                        "error: could not determine the home directory ($HOME)"
                    )
                );
                return ExitCode::FAILURE;
            }
        },
    };
    if cli.login_env {
        use_login_env(&mut paths);
    }
    reins_core::i18n::init(Some(&paths));
    match run(&cli, &paths) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// `--login-env`: toma el `PATH` de búsqueda y las variables de la shell de inicio
/// ([`reins_core::detect::app_launch_env`], el mismo criterio que la aplicación al abrirse
/// desde el Dock).
///
/// Dentro de WSL (`WSL_DISTRO_NAME` definida), el `PATH` hereda las carpetas de Windows
/// (`/mnt/c/…`); se quitan para no confundir el `claude` de Windows (sus lanzadores de npm)
/// con uno instalado en la distribución.
#[cfg(unix)]
fn use_login_env(paths: &mut Paths) {
    let launch = reins_core::detect::app_launch_env(&paths.home);
    let in_wsl = std::env::var_os("WSL_DISTRO_NAME").is_some_and(|v| !v.is_empty());
    paths.search_path = if in_wsl {
        launch.search_path.and_then(without_windows_dirs)
    } else {
        launch.search_path
    };
    paths.shell_env = launch.shell;
}

/// Quita de un `PATH` las carpetas de las unidades de Windows montadas en WSL (`/mnt/…`).
#[cfg(unix)]
fn without_windows_dirs(path: std::ffi::OsString) -> Option<std::ffi::OsString> {
    let dirs: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|dir| !dir.starts_with("/mnt"))
        .collect();
    if dirs.is_empty() {
        return None;
    }
    std::env::join_paths(dirs).ok()
}

/// `--login-env` en Windows: no hay shell de inicio que leer; se usa el entorno del proceso.
#[cfg(not(unix))]
fn use_login_env(_paths: &mut Paths) {}

/// `reins rpc`: migra la configuración heredada (un fallo solo se avisa, como al abrir la
/// aplicación) y atiende una petición por la entrada y la salida estándar.
///
/// La salida estándar queda reservada a la respuesta JSON; los avisos van a la de errores.
fn rpc(paths: &Paths) -> ExitCode {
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
    let code = reins_core::rpc::serve(paths, std::io::stdin(), &mut std::io::stdout().lock());
    ExitCode::from(code)
}

/// Ejecuta el subcomando y devuelve el código de salida.
fn run(cli: &Cli, paths: &Paths) -> Result<ExitCode> {
    // `rpc` migra por su cuenta: un fallo no debe impedir responder en JSON.
    if !matches!(cli.command, Command::Detect | Command::Rpc) {
        for done in profile::migrate_legacy(paths)? {
            eprintln!("{}", tr!("migrado: {done}", "migrated: {done}"));
        }
    }
    match &cli.command {
        Command::Rpc => Ok(rpc(paths)),
        Command::Detect => {
            let detections = reins_core::detect::detect(paths);
            if cli.json {
                print_json(&detections);
            } else {
                for d in &detections {
                    let state = if d.detected() {
                        pick("detectado", "detected")
                    } else {
                        pick("no detectado", "not detected")
                    };
                    println!("{:<7} {state}", d.provider.id());
                    println!(
                        "{}",
                        tr!(
                            "        binario: {}",
                            "        binary: {}",
                            d.binary
                                .as_ref()
                                .map_or("—".into(), |b| b.display().to_string())
                        )
                    );
                    println!(
                        "{}",
                        tr!(
                            "        versión: {}",
                            "        version: {}",
                            d.version.as_deref().unwrap_or("—")
                        )
                    );
                    let exists = if d.config_dir_exists {
                        ""
                    } else {
                        pick(" (no existe)", " (does not exist)")
                    };
                    println!(
                        "{}",
                        tr!(
                            "        carpeta: {}{exists}",
                            "        folder: {}{exists}",
                            d.config_dir.display()
                        )
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Status => {
            let status = reins_core::status(paths)?;
            if cli.json {
                print_json(&status);
            } else {
                print_status(&status);
            }
            Ok(exit_for(&status.findings))
        }
        Command::Plan => {
            let plan = reins_core::plan(paths)?;
            if cli.json {
                print_json(&plan);
            } else {
                print_plan(&plan);
            }
            Ok(if plan.can_apply() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Command::Apply { yes } => {
            let plan = reins_core::plan(paths)?;
            if !cli.json {
                print_plan(&plan);
            }
            if !plan.can_apply() {
                return Err(reins_core::Error::Refused(
                    pick(
                        "hay conflictos o errores; no se aplica nada",
                        "there are conflicts or errors; nothing is applied",
                    )
                    .into(),
                ));
            }
            if plan.changes() == 0 {
                if cli.json {
                    print_json(&serde_json::json!({ "applied": 0, "backup": null }));
                } else {
                    println!("{}", tr!("\nNada que aplicar.", "\nNothing to apply."));
                }
                return Ok(ExitCode::SUCCESS);
            }
            if !yes
                && !confirm(&tr!(
                    "\n¿Aplicar {} cambios?",
                    "\nApply {} changes?",
                    plan.changes()
                ))?
            {
                println!("{}", pick("Cancelado.", "Cancelled."));
                return Ok(ExitCode::SUCCESS);
            }
            let report = reins_core::apply(paths)?;
            if cli.json {
                print_json(&report);
            } else {
                println!(
                    "{}",
                    tr!(
                        "\nAplicados {} cambios. Respaldo: {}",
                        "\nApplied {} changes. Backup: {}",
                        report.applied,
                        report.backup.as_deref().unwrap_or("—")
                    )
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Rollback { yes } => {
            if !yes
                && !confirm(pick(
                    "¿Revertir la última aplicación?",
                    "Revert the last apply?",
                ))?
            {
                println!("{}", pick("Cancelado.", "Cancelled."));
                return Ok(ExitCode::SUCCESS);
            }
            let report = reins_core::rollback(paths)?;
            if cli.json {
                print_json(&report);
            } else {
                println!(
                    "{}",
                    tr!(
                        "Revertido el respaldo {}:",
                        "Backup {} reverted:",
                        report.backup
                    )
                );
                for path in &report.restored {
                    println!("  {}", path.display());
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Validate { file } => {
            let path = match file {
                Some(file) => file.clone(),
                None => match profile::active(paths)? {
                    Some((id, _)) => profile::profile_file(paths, &id),
                    None => paths.personal_layer(),
                },
            };
            let text =
                std::fs::read_to_string(&path).map_err(|e| reins_core::Error::io(&path, e))?;
            // Se valida con la ruta real para que los mensajes señalen el archivo correcto.
            let target = if path == paths.corporate_policy() {
                profile::POLICY_TARGET
            } else {
                ""
            };
            let problems = match reins_core::parse_target_text(paths, target, &text) {
                Ok(_) => Vec::new(),
                Err(err) => vec![err.to_string()],
            };
            if cli.json {
                print_json(&serde_json::json!({ "file": path, "problems": problems }));
            } else if problems.is_empty() {
                println!("{}", tr!("{}: válido", "{}: valid", path.display()));
            } else {
                for problem in &problems {
                    println!("{problem}");
                }
            }
            Ok(if problems.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Command::Profile(cmd) => run_profile(cli, paths, cmd),
        Command::Policy(cmd) => run_policy(cli, paths, cmd),
        Command::Library(cmd) => run_library(cli, paths, cmd),
        Command::Settings(cmd) => run_settings(cli, paths, cmd),
        Command::Env(cmd) => run_env(cli, paths, cmd),
        Command::Adopt {
            corporate_prefix,
            policy_name,
            profile: profile_id,
            decisions,
            apply,
        } => run_adopt(
            cli,
            paths,
            corporate_prefix,
            policy_name,
            profile_id,
            decisions,
            *apply,
        ),
        Command::Catalog { corporate } => {
            reins_core::migrate::ensure(paths)?;
            let catalog = if *corporate {
                profile::corporate_catalog(paths)
            } else {
                profile::personal_catalog(paths)
            };
            let index = catalog.index();
            if cli.json {
                print_json(&index);
            } else {
                for (title, list) in [
                    ("Skills", &index.skills),
                    (pick("Subagentes", "Subagents"), &index.agents),
                    ("MCP", &index.mcp),
                    ("Hooks", &index.hooks),
                    (pick("Instrucciones", "Instructions"), &index.instructions),
                ] {
                    println!("{title} ({}):", list.len());
                    for piece in list {
                        let short: String = piece.description.chars().take(90).collect();
                        println!("  {} · {short}", piece.name);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Migrate => {
            match reins_core::migrate::ensure(paths)? {
                None => println!(
                    "{}",
                    tr!(
                        "Ya migrado (o instalación nueva): nada que hacer.",
                        "Already migrated (or a new installation): nothing to do."
                    )
                ),
                Some(report) => {
                    if cli.json {
                        print_json(&report);
                    } else {
                        if let Some(b) = &report.backup {
                            println!("{}", tr!("Respaldo: {}", "Backup: {}", b.display()));
                        }
                        for d in &report.done {
                            println!("{}", tr!("Hecho: {d}", "Done: {d}"));
                        }
                        for f in &report.failed {
                            println!("{}", tr!("Falló: {f}", "Failed: {f}"));
                        }
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Conflicts => {
            let conflicts = reins_core::conflicts(paths)?;
            if cli.json {
                print_json(&conflicts);
            } else if conflicts.is_empty() {
                println!("{}", tr!("Sin conflictos.", "No conflicts."));
            } else {
                print_conflicts(&conflicts);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Problems => {
            let problems = reins_core::problems(paths, None, &[])?;
            if cli.json {
                print_json(&problems);
            } else {
                print_problems(&problems);
            }
            Ok(if problems.iter().any(|p| p.level == Level::Error) {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Drift(cmd) => run_drift(paths, cmd),
        Command::Assistant {
            agent,
            profile: id,
            web,
            skills,
            save,
            problems,
            request,
        } => {
            let id = match id {
                Some(id) => id.clone(),
                None => profile::active(paths)?.map(|(id, _)| id).ok_or_else(|| {
                    reins_core::Error::Refused(
                        pick(
                            "no hay perfil activo; usa --profile",
                            "there is no active profile; use --profile",
                        )
                        .into(),
                    )
                })?,
            };
            let attachments = reins_core::ChatAttachments {
                skills: skills.clone(),
                web: *web,
                problems: problems.clone(),
                probes: probes_for(paths, problems)?,
                ..Default::default()
            };
            let request = match request {
                Some(request) => request.clone(),
                None => reins_core::problems(paths, Some(&id), &attachments.probes)?
                    .into_iter()
                    .filter(|p| problems.contains(&p.id))
                    .map(|p| p.request.unwrap_or(p.message))
                    .reduce(|all, one| format!("{all}\n{one}"))
                    .unwrap_or_else(|| {
                        pick("¿Sigue habiendo un problema?", "Is there still a problem?").into()
                    }),
            };
            if !cli.json && !problems.is_empty() {
                print_evidence(
                    &reins_core::assistant_evidence(paths, &id, &attachments)?,
                    *agent,
                );
            }
            let reply = reins_core::chat_profile(
                paths,
                &id,
                None,
                &[],
                &request,
                &attachments,
                *agent,
                &Cancel::default(),
            )?;
            if cli.json {
                print_json(&reply);
            } else {
                print_reply(&reply);
            }
            // Con la garantía `confirm` desactivada se guarda sin `--save`.
            if *save || !reply.confirm {
                // `--save` se escribió antes de ver la propuesta: si nace de contenido ajeno o
                // saca algo de la cuarentena, hay que confirmarla ahora (spec 24, 7).
                let approves = reply.actions.iter().any(|a| {
                    matches!(
                        a.action,
                        Some(reins_core::actions::Action::ApproveQuarantined { .. })
                    )
                });
                let unseen = reply.foreign || approves;
                let nothing =
                    reply.proposal.is_none() && reply.files.is_empty() && reply.actions.is_empty();
                if unseen
                    && !nothing
                    && (cli.json
                        || !confirm(pick("¿Guardar esta propuesta?", "Save this proposal?"))?)
                {
                    return Err(reins_core::Error::Refused(
                        pick("no se guarda: la propuesta parte de contenido ajeno y hay que confirmarla tras leerla", "not saved: the proposal is based on content from others and must be confirmed \
                         after reading it").into(),
                    ));
                }
                let others = !reply.files.is_empty() || !reply.actions.is_empty();
                if reply.proposal.is_none() && !others {
                    return Err(reins_core::Error::Refused(
                        pick(
                            "el asistente no propuso ningún cambio",
                            "the assistant did not propose any change",
                        )
                        .into(),
                    ));
                }
                if reply
                    .proposal
                    .as_ref()
                    .is_some_and(|p| !p.problems.is_empty())
                {
                    return Err(reins_core::Error::Refused(
                        pick(
                            "la propuesta no es válida; no se guarda",
                            "the proposal is not valid; it is not saved",
                        )
                        .into(),
                    ));
                }
                // Todo o nada: si un archivo o una acción tiene problemas, no se guarda
                // tampoco el perfil (antes quedaba guardado a medias).
                if reply.files.iter().any(|f| !f.problems.is_empty())
                    || reply.actions.iter().any(|a| !a.problems.is_empty())
                {
                    return Err(reins_core::Error::Refused(
                        pick(
                            "hay archivos o acciones con problemas; no se guarda nada",
                            "there are files or actions with problems; nothing is saved",
                        )
                        .into(),
                    ));
                }
                if let Some(proposal) = &reply.proposal {
                    if id == profile::POLICY_TARGET {
                        profile::save_policy_text(paths, &proposal.text)?;
                    } else {
                        profile::save_text(paths, &id, &proposal.text)?;
                    }
                    println!(
                        "{}",
                        tr!("Propuesta guardada en «{id}».", "Proposal saved in “{id}”.")
                    );
                }
                if others {
                    let report =
                        reins_core::actions::save(paths, &id, &reply.files, &reply.actions)?;
                    print_save_report(&report);
                }
                for check in reins_core::check_problems(paths, Some(&id), problems)? {
                    print_check(&check);
                }
                println!(
                    "{}",
                    tr!(
                        "Revisa con `reins plan` y aplica con `reins apply`.",
                        "Review with `reins plan` and apply with `reins apply`."
                    )
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Verify {
            agent,
            delegation: Some(target),
        } => {
            use reins_core::verify::DelegationTarget;
            let target = match target.as_str() {
                "codex" => DelegationTarget::Codex,
                "off" => DelegationTarget::Disabled,
                name => DelegationTarget::Agent(name.to_string()),
            };
            let report = reins_core::verify_delegation(paths, *agent, target, &Cancel::default())?;
            if cli.json {
                print_json(&report);
            } else {
                println!("{}", report.summary);
                if !report.delegated_to.is_empty() {
                    println!(
                        "{}",
                        tr!(
                            "Delegó en: {}",
                            "Delegated to: {}",
                            report.delegated_to.join(", ")
                        )
                    );
                }
                if let Some(cost) = report.cost_usd {
                    println!("{} s · coste informado: {cost:.4} USD", report.seconds);
                }
            }
            Ok(if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Command::Verify {
            agent,
            delegation: None,
        } => {
            let report = reins_core::verify(paths, *agent, &Cancel::default())?;
            if cli.json {
                print_json(&report);
                return Ok(ExitCode::SUCCESS);
            }
            use reins_core::verify::{Kind, Outcome};
            for item in &report.items {
                let kind = match item.kind {
                    Kind::Skill => "skill",
                    Kind::Agent => pick("subagente", "subagent"),
                    Kind::Mcp => "MCP",
                };
                let outcome = match item.outcome {
                    Outcome::Verified => pick("verificado", "verified"),
                    Outcome::Missing => pick("NO CARGADO", "NOT LOADED"),
                    Outcome::Foreign => pick("ajeno a Reins", "outside Reins"),
                    Outcome::Manual => "manual",
                };
                println!("{outcome:<14} {kind:<10} {}", item.name);
            }
            let missing = report
                .items
                .iter()
                .filter(|i| i.outcome == Outcome::Missing)
                .count();
            println!(
                "{}",
                tr!(
                    "\n{} piezas comprobadas en {} s; {missing} no cargadas. Es lo que el agente dice ver.",
                    "\n{} pieces checked in {} s; {missing} not loaded. This is what the agent \
                     says it sees.",
                    report.items.len(),
                    report.seconds
                )
            );
            Ok(if missing == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
    }
}

fn run_profile(cli: &Cli, paths: &Paths, cmd: &ProfileCmd) -> Result<ExitCode> {
    match cmd {
        ProfileCmd::List => {
            let profiles = profile::list(paths)?;
            if cli.json {
                print_json(&profiles);
            } else if profiles.is_empty() {
                println!(
                    "{}",
                    tr!(
                        "No hay perfiles. Crea uno con `reins profile create <nombre>`.",
                        "There are no profiles. Create one with `reins profile create <name>`."
                    )
                );
            } else {
                for p in &profiles {
                    let mark = if p.active { "*" } else { " " };
                    println!(
                        "{}",
                        tr!(
                            "{mark} {:<20} {} ({} subagentes, {} MCP, {} skills)",
                            "{mark} {:<20} {} ({} subagents, {} MCP, {} skills)",
                            p.id,
                            p.name,
                            p.agents,
                            p.mcp,
                            p.skills
                        )
                    );
                    if let Some(problem) = &p.problem {
                        println!(
                            "{}",
                            tr!("    problema: {problem}", "    problem: {problem}")
                        );
                    }
                }
                println!("{}", tr!("\n(* = activo)", "\n(* = active)"));
            }
        }
        ProfileCmd::Show { id } => {
            if cli.json {
                print_json(&serde_json::json!({
                    "id": id,
                    "path": profile::profile_file(paths, id),
                    "layer": profile::load(paths, id)?,
                    "text": profile::load_text(paths, id)?,
                }));
            } else {
                println!("{}", profile::load_text(paths, id)?);
            }
        }
        ProfileCmd::Create { name, from } => {
            let id = profile::create(paths, name, from.as_deref())?;
            println!("{}", tr!("Perfil creado: {id}", "Profile created: {id}"));
        }
        ProfileCmd::Activate { id } => {
            profile::activate(paths, Some(id))?;
            println!(
                "{}",
                tr!(
                    "Perfil activo: {id}. Revisa con `reins plan` y aplica con `reins apply`.",
                    "Active profile: {id}. Review with `reins plan` and apply with `reins apply`."
                )
            );
        }
        ProfileCmd::Deactivate => {
            profile::activate(paths, None)?;
            println!("{}", tr!("Sin perfil activo.", "No active profile."));
        }
        ProfileCmd::Delete { id } => {
            profile::delete(paths, id)?;
            println!("{}", tr!("Perfil eliminado: {id}", "Profile deleted: {id}"));
        }
        ProfileCmd::Export { id, file } => {
            let report = bundle::export(paths, Some(id), file)?;
            print_export(cli, &report);
        }
        ProfileCmd::Import { file } => {
            let report = reins_core::import_bundle(paths, file, false, &Cancel::default())?;
            print_bundle_import(cli, &report);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_policy(cli: &Cli, paths: &Paths, cmd: &PolicyCmd) -> Result<ExitCode> {
    match cmd {
        PolicyCmd::List => {
            reins_core::migrate::ensure(paths)?;
            let list = reins_core::corporate::list(paths)?;
            if cli.json {
                print_json(&list);
            } else if list.is_empty() {
                println!(
                    "{}",
                    tr!(
                        "No hay perfiles corporativos.",
                        "There are no corporate profiles."
                    )
                );
            } else {
                for c in list {
                    println!(
                        "{}",
                        tr!(
                            "{} {} «{}»{}",
                            "{} {} “{}”{}",
                            if c.active { "*" } else { " " },
                            c.id,
                            c.name,
                            c.version.map(|v| format!(" v{v}")).unwrap_or_default()
                        )
                    );
                }
            }
        }
        PolicyCmd::Create { name } => {
            reins_core::migrate::ensure(paths)?;
            let id = reins_core::corporate::create(paths, name)?;
            println!(
                "{}",
                tr!(
                    "Perfil corporativo «{id}» creado y activo.",
                    "Corporate profile “{id}” created and active."
                )
            );
        }
        PolicyCmd::Activate { id } => {
            reins_core::corporate::activate(paths, Some(id))?;
            println!(
                "{}",
                tr!(
                    "Corporativo activo: «{id}». Revisa con `reins plan`.",
                    "Active corporate profile: “{id}”. Review with `reins plan`."
                )
            );
        }
        PolicyCmd::Deactivate => {
            reins_core::corporate::activate(paths, None)?;
            println!(
                "{}",
                tr!(
                    "Sin corporativo activo. Revisa con `reins plan`.",
                    "No active corporate profile. Review with `reins plan`."
                )
            );
        }
        PolicyCmd::Delete { id } => {
            reins_core::corporate::delete(paths, id)?;
            println!(
                "{}",
                tr!(
                    "Perfil corporativo «{id}» eliminado.",
                    "Corporate profile “{id}” deleted."
                )
            );
        }
        PolicyCmd::Show => {
            let text = profile::load_policy_text(paths)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "path": paths.corporate_policy(),
                    "layer": profile::load_policy(paths)?,
                    "text": text,
                }));
            } else {
                match text {
                    Some(text) => println!("{text}"),
                    None => println!(
                        "{}",
                        tr!(
                            "No hay política corporativa.",
                            "There is no corporate policy."
                        )
                    ),
                }
            }
        }
        PolicyCmd::Export { file } => {
            let report = bundle::export(paths, None, file)?;
            print_export(cli, &report);
        }
        PolicyCmd::Import {
            file,
            allow_downgrade,
        } => {
            let report =
                reins_core::import_bundle(paths, file, *allow_downgrade, &Cancel::default())?;
            print_bundle_import(cli, &report);
        }
        PolicyCmd::Save { file } => {
            let text = std::fs::read_to_string(file).map_err(|e| reins_core::Error::io(file, e))?;
            profile::save_policy_text(paths, &text)?;
            println!(
                "{}",
                tr!(
                    "Política guardada y archivada. Revisa con `reins plan` y aplica con `reins apply`.",
                    "Policy saved and archived. Review with `reins plan` and apply with `reins \
                     apply`."
                )
            );
        }
        PolicyCmd::Inspect { file } => {
            let info = bundle::inspect(paths, file)?;
            if cli.json {
                print_json(&info);
            } else {
                println!(
                    "{}",
                    tr!(
                        "{:?}: {} — versión {} (activa: {}), {} skills",
                        "{:?}: {} — version {} (active: {}), {} skills",
                        info.kind,
                        info.name
                            .as_deref()
                            .unwrap_or(pick("sin nombre", "no name")),
                        info.version.as_deref().unwrap_or("—"),
                        info.current_version.as_deref().unwrap_or("—"),
                        info.skills.len()
                    )
                );
                if info.downgrade {
                    println!(
                        "{}",
                        tr!(
                            "Aviso: es anterior a la política activa; importarla requiere --allow-downgrade.",
                            "Warning: it is earlier than the active policy; importing it requires \
                             --allow-downgrade."
                        )
                    );
                }
            }
        }
        PolicyCmd::History => {
            let entries = history::list(paths)?;
            if cli.json {
                print_json(&entries);
            } else if entries.is_empty() {
                println!(
                    "{}",
                    tr!(
                        "No hay versiones archivadas.",
                        "There are no archived versions."
                    )
                );
            } else {
                for e in &entries {
                    println!(
                        "{:<32} {:<10} {:<9} {} skills — {}{}",
                        e.id,
                        e.version.as_deref().unwrap_or("—"),
                        format!("{:?}", e.reason).to_lowercase(),
                        e.skills.len(),
                        e.name,
                        e.source
                            .as_deref()
                            .map(|s| tr!(" (desde {s})", " (from {s})"))
                            .unwrap_or_default()
                    );
                }
            }
        }
        PolicyCmd::Diff { from, to } => {
            let diff = history::diff(paths, from, to.as_deref())?;
            if cli.json {
                print_json(&diff);
            } else {
                for line in diff
                    .lines
                    .iter()
                    .filter(|l| l.kind != reins_core::diff::LineKind::Same)
                {
                    let sign = match line.kind {
                        reins_core::diff::LineKind::Added => "+",
                        _ => "-",
                    };
                    println!("{sign} {}", line.text);
                }
                for (label, names) in [
                    (pick("Skills añadidas", "Skills added"), &diff.skills_added),
                    (
                        pick("Skills quitadas", "Skills removed"),
                        &diff.skills_removed,
                    ),
                    (
                        pick("Skills modificadas", "Skills modified"),
                        &diff.skills_changed,
                    ),
                ] {
                    if !names.is_empty() {
                        println!("{label}: {}", names.join(", "));
                    }
                }
            }
        }
        PolicyCmd::Restore { id } => {
            let entry = history::restore(paths, id)?;
            if cli.json {
                print_json(&entry);
            } else {
                println!(
                    "{}",
                    tr!(
                        "Versión {id} restaurada. Revisa con `reins plan` y aplica con `reins apply`.",
                        "Version {id} restored. Review with `reins plan` and apply with `reins apply`."
                    )
                );
            }
        }
        PolicyCmd::ExportVersion { id, file } => {
            let report = history::export(paths, id, file)?;
            print_export(cli, &report);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_library(cli: &Cli, paths: &Paths, cmd: &LibraryCmd) -> Result<ExitCode> {
    match cmd {
        LibraryCmd::List => {
            let index = library::load_index(paths)?;
            if cli.json {
                print_json(&index);
            } else {
                println!("Skills ({}):", index.skills.len());
                for skill in index.skills.values() {
                    let scope = match skill.scope {
                        Scope::Personal => "personal",
                        Scope::Corporate => pick("corporativa", "corporate"),
                    };
                    let modified = if skill.modified {
                        pick(" (modificada)", " (modified)")
                    } else {
                        ""
                    };
                    println!("  {:<24} {scope}{modified} — {}", skill.name, skill.source);
                    if let Some(details) = provenance_text(&skill.provenance) {
                        println!("  {:<24} {details}", "");
                    }
                    let approval =
                        index
                            .approvals
                            .get(&format!("{}/{}", scope_id(skill.scope), skill.name));
                    if let Some(reason) = approval.and_then(|a| a.reason.as_ref()) {
                        println!("  {:<24} aprobada: {reason}", "");
                    }
                }
                println!(
                    "{}",
                    tr!(
                        "\nCuarentena ({}):",
                        "\nQuarantine ({}):",
                        index.quarantine.len()
                    )
                );
                for item in index.quarantine.values() {
                    println!(
                        "{}",
                        tr!(
                            "  {} — {} hallazgos — {}",
                            "  {} — {} findings — {}",
                            item.id,
                            item.findings.len(),
                            item.source
                        )
                    );
                    if let Some(details) = provenance_text(&item.provenance) {
                        println!("      {details}");
                    }
                    print_scan(&reins_core::scan::group(&item.findings));
                }
            }
        }
        LibraryCmd::Add {
            source,
            profile: attach_to,
            replace,
            rename,
            corporate,
            dry_run,
            only,
            exclude,
            skills_only,
        } => {
            let source = if source.starts_with("https://") || source.starts_with("http://") {
                ImportSource::Url {
                    url: source.clone(),
                }
            } else if source.ends_with(".zip") {
                ImportSource::Zip {
                    path: PathBuf::from(source),
                }
            } else {
                ImportSource::Folder {
                    path: PathBuf::from(source),
                }
            };
            let options = ImportOptions {
                scope: corporate.then_some(Scope::Corporate),
                attach_to: if *corporate {
                    Some(profile::POLICY_TARGET.to_string())
                } else {
                    attach_to.clone()
                },
                on_conflict: if *replace {
                    OnConflict::Replace
                } else {
                    OnConflict::Keep
                },
                rename: rename.clone(),
                source_label: None,
                dry_run: *dry_run,
                only: only.clone(),
                exclude: exclude.clone(),
                skills_only: *skills_only,
                expected_sha256: None,
            };
            let report = reins_core::import_skills(paths, &source, &options, &Cancel::default())?;
            if cli.json {
                print_json(&report);
            } else {
                print_import(&report);
            }
        }
        LibraryCmd::Outdated => {
            let list = reins_core::outdated_skills(paths)?;
            if cli.json {
                print_json(&list);
                return Ok(ExitCode::SUCCESS);
            }
            if list.is_empty() {
                println!(
                    "{}",
                    tr!(
                        "Ninguna skill de la biblioteca tiene un origen de GitHub conocido.",
                        "No skill in the library has a known GitHub source."
                    )
                );
            }
            for status in &list {
                let state = match status.state {
                    UpdateState::Current => pick("al día", "up to date"),
                    UpdateState::Outdated => pick("NUEVA", "NEW"),
                    UpdateState::Unknown => pick("sin comprobar", "not checked"),
                };
                let local = if status.local_changes {
                    pick(" (con cambios propios)", " (with changes of its own)")
                } else {
                    ""
                };
                println!(
                    "  {state:<14} {}{local} — {}",
                    status.name,
                    status
                        .detail
                        .clone()
                        .unwrap_or_else(|| status.origin.repository())
                );
            }
        }
        LibraryCmd::Update {
            name,
            corporate,
            yes,
            discard_local,
            explain,
            agent,
        } => {
            let scope = if *corporate {
                Scope::Corporate
            } else {
                Scope::Personal
            };
            let run = |mode, commit: Option<&str>| {
                reins_core::update_skill(paths, scope, name, mode, commit, &Cancel::default())
            };
            let write = if *discard_local {
                Mode::Discard
            } else {
                Mode::Apply
            };
            if *explain {
                let preview = run(Mode::Preview, None)?;
                if preview.action == ImportAction::Skipped {
                    println!(
                        "{}",
                        tr!("{name} ya está al día.", "{name} is already up to date.")
                    );
                    return Ok(ExitCode::SUCCESS);
                }
                let agent = reviewer(paths, *agent)?;
                let review = reins_core::explain_update(
                    paths,
                    scope,
                    name,
                    &preview.to,
                    agent,
                    &Cancel::default(),
                )?;
                if cli.json {
                    print_json(&review);
                } else {
                    println!(
                        "{}",
                        tr!("{name}: versión {}", "{name}: version {}", preview.to)
                    );
                    print_review(&review);
                }
                return Ok(ExitCode::SUCCESS);
            }
            if cli.json {
                print_json(&run(if *yes { write } else { Mode::Preview }, None)?);
                return Ok(ExitCode::SUCCESS);
            }
            let preview = run(Mode::Preview, None)?;
            if preview.action == ImportAction::Skipped {
                println!(
                    "{}",
                    tr!("{name} ya está al día.", "{name} is already up to date.")
                );
                return Ok(ExitCode::SUCCESS);
            }
            print_changes(&preview.changes);
            println!();
            print_scan(&preview.findings);
            for note in &preview.notes {
                println!("{}", tr!("nota: {note}", "note: {note}"));
            }
            if preview.local_changes && !discard_local {
                println!(
                    "{}",
                    tr!(
                        "La copia instalada tiene cambios propios. Para perderlos, repite con --discard-local.",
                        "The installed copy has changes of its own. To lose them, run it again with \
                         --discard-local."
                    )
                );
                return Ok(ExitCode::SUCCESS);
            }
            if *yes || confirm(pick("¿Instalar esta versión?", "Install this version?"))? {
                let done = run(write, Some(&preview.to))?;
                for note in &done.notes {
                    println!("{}", tr!("nota: {note}", "note: {note}"));
                }
                if done.action == ImportAction::Quarantined {
                    println!(
                        "{}",
                        tr!(
                            "La versión nueva está en cuarentena; la instalada sigue en uso.",
                            "The new version is in quarantine; the installed one is still in use."
                        )
                    );
                } else {
                    println!("{}", tr!("Actualizada: {name}", "Updated: {name}"));
                }
            }
        }
        LibraryCmd::Approve {
            ids,
            reason,
            replace,
        } => {
            let policy = if *replace {
                OnConflict::Replace
            } else {
                OnConflict::Keep
            };
            // Un fallo no impide las demás, pero el código de salida lo refleja.
            let mut failed = false;
            for id in ids {
                match library::approve(paths, id, policy, reason.as_deref()) {
                    Ok(name) => println!(
                        "{}",
                        tr!(
                            "Aprobada e instalada: {name}",
                            "Approved and installed: {name}"
                        )
                    ),
                    Err(err) => {
                        failed = true;
                        eprintln!("error: {id}: {err}");
                    }
                }
            }
            if failed {
                return Ok(ExitCode::FAILURE);
            }
        }
        LibraryCmd::Reject { id } => {
            library::reject(paths, id)?;
            println!(
                "{}",
                tr!("Rechazada y borrada: {id}", "Rejected and deleted: {id}")
            );
        }
        LibraryCmd::Review { ids, agent } => {
            let agent = reviewer(paths, *agent)?;
            // Una por una: un fallo no detiene las demás, pero el código de salida lo refleja.
            let mut reviews = Vec::new();
            let mut failed = false;
            for (index, id) in ids.iter().enumerate() {
                if ids.len() > 1 && !cli.json {
                    println!(
                        "{}",
                        tr!("{} de {}: {id}", "{} from {}: {id}", index + 1, ids.len())
                    );
                }
                match reins_core::review_quarantined(paths, id, agent, &Cancel::default()) {
                    Ok(review) if cli.json => reviews.push(review),
                    Ok(review) => print_review(&review),
                    Err(err) => {
                        failed = true;
                        eprintln!("error: {id}: {err}");
                    }
                }
            }
            if cli.json {
                match reviews.as_slice() {
                    [one] if ids.len() == 1 => print_json(one),
                    all => print_json(&all),
                }
            }
            if failed {
                return Ok(ExitCode::FAILURE);
            }
        }
        LibraryCmd::Clean {
            id,
            agent,
            goal,
            yes,
        } => {
            let proposal =
                reins_core::propose_cleanup(paths, id, *agent, goal, &Cancel::default())?;
            // Con --json se devuelve la propuesta y solo se aplica con --yes (sin preguntar).
            if cli.json {
                print_json(&proposal);
                if *yes {
                    let security = reins_core::security(paths)?;
                    library::accept_cleanup(paths, id, &security)?;
                }
                return Ok(ExitCode::SUCCESS);
            }
            println!("{}", proposal.explanation);
            print_changes(&proposal.changes);
            if *yes
                || confirm(pick(
                    "\n¿Aplicar esta limpieza a la copia en cuarentena?",
                    "\nApply this cleanup to the copy in quarantine?",
                ))?
            {
                let security = reins_core::security(paths)?;
                let item = library::accept_cleanup(paths, id, &security)?;
                println!(
                    "{}",
                    tr!(
                        "Limpieza aplicada. Hallazgos tras volver a analizar: {}. Sigue en cuarentena hasta que la apruebes.",
                        "Cleanup applied. Findings after scanning again: {}. It stays in quarantine \
                         until you approve it.",
                        item.findings
                            .iter()
                            .filter(|f| f.severity != reins_core::scan::Severity::Info)
                            .count()
                    )
                );
            }
        }
        LibraryCmd::Remove { name } => {
            library::remove(paths, Scope::Personal, name)?;
            println!(
                "{}",
                tr!(
                    "Eliminada de la biblioteca: {name}",
                    "Deleted from the library: {name}"
                )
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Idioma elegido y, si es el del sistema, cuál resulta.
fn language_text(paths: &Paths) -> Result<String> {
    let name = |lang| match lang {
        i18n::Lang::Es => "español",
        i18n::Lang::En => "English",
    };
    let choice = i18n::choice(paths)?;
    Ok(match choice.setting {
        Some(lang) => name(lang).into(),
        None => tr!(
            "el del sistema ({})",
            "the system's ({})",
            name(choice.effective)
        ),
    })
}

fn run_settings(cli: &Cli, paths: &Paths, cmd: &SettingsCmd) -> Result<ExitCode> {
    match cmd {
        SettingsCmd::Show => {
            let security = reins_core::security(paths)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "user": settings::Settings::load(paths)?.security,
                    "effective": security,
                    "language": i18n::choice(paths)?,
                }));
            } else {
                println!(
                    "{}",
                    tr!(
                        "Nivel:                {:?}",
                        "Level:                {:?}",
                        security.level
                    )
                );
                println!(
                    "{}",
                    tr!(
                        "Scripts sin revisión: {}",
                        "Scripts, no review:   {}",
                        security.allow_scripts
                    )
                );
                println!(
                    "{}",
                    tr!(
                        "Red sin revisión:     {}",
                        "Network, no review:   {}",
                        security.allow_network
                    )
                );
                println!(
                    "{}",
                    tr!(
                        "Dominios permitidos:  {}",
                        "Allowed domains:      {}",
                        security.allowed_domains.join(", ")
                    )
                );
                println!(
                    "{}",
                    tr!(
                        "Revisión con agente:  {}",
                        "Agent review:         {}",
                        security.agent_review
                    )
                );
                println!(
                    "{}",
                    tr!(
                        "Revisor:              {}",
                        "Reviewer:             {}",
                        security.reviewer.map(|p| p.id()).unwrap_or("—")
                    )
                );
                println!(
                    "{}",
                    tr!(
                        "Idioma:               {}",
                        "Language:             {}",
                        language_text(paths)?
                    )
                );
                if !security.locked.is_empty() {
                    println!(
                        "{}",
                        tr!(
                            "Fijados por la política: {}",
                            "Set by the policy: {}",
                            security.locked.join(", ")
                        )
                    );
                }
            }
        }
        SettingsCmd::Set { key, value } if key == "language" => {
            let language = match value.as_str() {
                "es" => Some(i18n::Lang::Es),
                "en" => Some(i18n::Lang::En),
                "system" => None,
                _ => {
                    return Err(reins_core::Error::Refused(
                        pick("usa es, en o system", "use es, en or system").into(),
                    ));
                }
            };
            i18n::choose(paths, language)?;
            println!(
                "{}",
                tr!(
                    "Ajuste guardado: {key} = {value}",
                    "Setting saved: {key} = {value}"
                )
            );
        }
        SettingsCmd::Set { key, value } => {
            let mut user = settings::Settings::load(paths)?.security;
            let bool_value = || match value.as_str() {
                "true" | "si" | "sí" => Ok(true),
                "false" | "no" => Ok(false),
                _ => Err(reins_core::Error::Refused(tr!(
                    "valor no válido: {value} (usa true o false)",
                    "invalid value: {value} (use true or false)"
                ))),
            };
            match key.as_str() {
                "level" => {
                    user.level = Some(match value.as_str() {
                        "strict" => SecurityLevel::Strict,
                        "standard" => SecurityLevel::Standard,
                        "permissive" => SecurityLevel::Permissive,
                        _ => {
                            return Err(reins_core::Error::Refused(
                                pick(
                                    "usa strict, standard o permissive",
                                    "use strict, standard or permissive",
                                )
                                .into(),
                            ));
                        }
                    })
                }
                "allow_scripts" => user.allow_scripts = Some(bool_value()?),
                "allow_network" => user.allow_network = Some(bool_value()?),
                "agent_review" => user.agent_review = Some(bool_value()?),
                "allowed_domains" => {
                    user.allowed_domains = Some(
                        value
                            .split(',')
                            .map(|d| d.trim().to_lowercase())
                            .filter(|d| !d.is_empty())
                            .collect(),
                    )
                }
                "reviewer" => {
                    user.reviewer = Some(parse_provider(value).map_err(reins_core::Error::Refused)?)
                }
                other => {
                    return Err(reins_core::Error::Refused(tr!(
                        "ajuste desconocido: {other}",
                        "unknown setting: {other}"
                    )));
                }
            }
            let policy = profile::load_policy(paths)?;
            settings::update_security(paths, user, policy.as_ref())?;
            println!(
                "{}",
                tr!(
                    "Ajuste guardado: {key} = {value}",
                    "Setting saved: {key} = {value}"
                )
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_env(cli: &Cli, paths: &Paths, cmd: &EnvCmd) -> Result<ExitCode> {
    match cmd {
        EnvCmd::List => {
            let status = reins_core::env_status(paths)?;
            if cli.json {
                print_json(&status);
                return Ok(ExitCode::SUCCESS);
            }
            println!(
                "{}",
                tr!(
                    "Almacén: {}{}",
                    "Store: {}{}",
                    status.store.display(),
                    if status.store_exists {
                        ""
                    } else {
                        pick(" (no existe)", " (does not exist)")
                    }
                )
            );
            if let Some(problem) = &status.store_problem {
                println!("{}", tr!("problema: {problem}", "problem: {problem}"));
            }
            if !status.loaded_by_shell {
                println!(
                    "{}",
                    tr!(
                        "Tu shell no carga el almacén. Añade a ~/.zprofile:\n  {}",
                        "Your shell does not load the store. Add to ~/.zprofile:\n  {}",
                        status.shell_snippet
                    )
                );
            }
            println!();
            for r in &status.requirements {
                let state = if r.in_store || r.in_environment {
                    pick("definida", "defined")
                } else if r.required {
                    pick("FALTA", "MISSING")
                } else {
                    pick("opcional", "optional")
                };
                let kind = if r.pattern {
                    pick(" (patrón)", " (pattern)")
                } else {
                    ""
                };
                println!("  {state:<9} {}{kind} — {}", r.name, r.used_by.join(", "));
            }
            if !status.commands.is_empty() {
                println!("\nProgramas:");
            }
            for c in &status.commands {
                let state = match (&c.path, c.required) {
                    (Some(_), _) => pick("instalado", "installed"),
                    (None, true) => pick("FALTA", "MISSING"),
                    (None, false) => pick("no está", "not found"),
                };
                println!("  {state:<9} {} — {}", c.name, c.used_by.join(", "));
            }
            if !status.unused.is_empty() {
                println!(
                    "{}",
                    tr!(
                        "\nEn el almacén sin uso declarado: {}",
                        "\nIn the store with no declared use: {}",
                        status.unused.join(", ")
                    )
                );
            }
        }
        EnvCmd::Set { name } => {
            eprintln!(
                "{}",
                tr!(
                    "Escribe el valor de {name} y pulsa Intro (o pásalo por una tubería):",
                    "Type the value of {name} and press Return (or pass it through a pipe):"
                )
            );
            let mut value = String::new();
            std::io::stdin()
                .lock()
                .read_line(&mut value)
                .map_err(|e| reins_core::Error::io(std::path::Path::new("<stdin>"), e))?;
            reins_core::env::set_value(paths, name, value.trim_end_matches(['\n', '\r']))?;
            println!(
                "{}",
                tr!(
                    "{name} guardada en {}",
                    "{name} saved in {}",
                    reins_core::env::store_path(paths)?.display()
                )
            );
        }
        EnvCmd::Unset { name } => {
            reins_core::env::unset_value(paths, name)?;
            println!(
                "{}",
                tr!(
                    "{name} quitada del almacén",
                    "{name} removed from the store"
                )
            );
        }
        EnvCmd::UseFile { file } => {
            reins_core::env::use_store(paths, file)?;
            println!("{}", tr!("Almacén: {}", "Store: {}", file.display()));
        }
        EnvCmd::Shell => {
            let store = reins_core::env::store_path(paths)?;
            println!("{}", reins_core::env::shell_snippet(&store, &paths.home));
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn run_adopt(
    cli: &Cli,
    paths: &Paths,
    corporate_prefix: &Option<String>,
    policy_name: &Option<String>,
    profile_id: &Option<String>,
    decisions: &[String],
    apply: bool,
) -> Result<ExitCode> {
    let mut parsed = std::collections::BTreeMap::new();
    for decision in decisions {
        let (id, dest) = decision.split_once('=').ok_or_else(|| {
            reins_core::Error::Refused(tr!(
                "usa id=destino: {decision}",
                "use id=destination: {decision}"
            ))
        })?;
        let dest = match dest {
            "personal" => reins_core::adopt::Destination::Personal,
            "corporate" => reins_core::adopt::Destination::Corporate,
            "ignore" => reins_core::adopt::Destination::Ignore,
            other => {
                return Err(reins_core::Error::Refused(tr!(
                    "destino desconocido: {other}",
                    "unknown destination: {other}"
                )));
            }
        };
        parsed.insert(id.to_string(), dest);
    }
    if !apply {
        let found = reins_core::discover(paths, corporate_prefix.as_deref())?;
        if cli.json {
            print_json(&found);
            return Ok(ExitCode::SUCCESS);
        }
        for item in &found.items {
            let dest = parsed.get(&item.id).copied().unwrap_or(item.suggested);
            let dest = match dest {
                reins_core::adopt::Destination::Personal => "personal",
                reins_core::adopt::Destination::Corporate => pick("corporativa", "corporate"),
                reins_core::adopt::Destination::Ignore => pick("ignorar", "ignore"),
            };
            let providers: Vec<&str> = item.providers.iter().map(|p| p.id()).collect();
            let summary: String = item.summary.chars().take(70).collect();
            println!(
                "{dest:<11} {:<40} [{}] {summary}",
                item.id,
                providers.join("+")
            );
            for note in &item.notes {
                println!("            · {note}");
            }
        }
        println!(
            "{}",
            tr!(
                "\nRevisa los destinos (cámbialos con --set id=destino) y repite con --apply.",
                "\nReview the destinations (change them with --set id=destination) and run it \
                 again with --apply."
            )
        );
        return Ok(ExitCode::SUCCESS);
    }
    let request = reins_core::adopt::AdoptRequest {
        decisions: parsed,
        profile_id: profile_id.clone(),
        profile_name: None,
        policy_name: policy_name.clone(),
        corporate_prefix: corporate_prefix.clone(),
    };
    let report = reins_core::adopt(paths, &request)?;
    if cli.json {
        print_json(&report);
    } else {
        println!(
            "{}",
            tr!(
                "Perfil personal: {}",
                "Personal profile: {}",
                report.profile_id.as_deref().unwrap_or("—")
            )
        );
        println!(
            "{}",
            tr!(
                "Adoptados en el perfil: {}",
                "Adopted into the profile: {}",
                report.personal.len()
            )
        );
        println!(
            "{}",
            tr!(
                "Adoptados en la política: {}",
                "Adopted into the policy: {}",
                report.corporate.len()
            )
        );
        println!(
            "{}",
            tr!(
                "Destinos instalados que Reins pasa a gestionar: {}",
                "Installed targets Reins now manages: {}",
                report.owned
            )
        );
        for note in &report.notes {
            println!("{}", tr!("nota: {note}", "note: {note}"));
        }
        println!(
            "{}",
            tr!(
                "\nRevisa `reins plan`: lo adoptado debería aparecer sin cambios o con ajustes de formato.",
                "\nReview `reins plan`: what you adopted should show no changes, or only \
                 formatting ones."
            )
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// Hallazgos agrupados, uno por línea.
fn print_scan(groups: &[FindingGroup]) {
    for g in groups {
        let mark = if g.accepted {
            pick(" (ya aceptado)", " (already accepted)")
        } else {
            ""
        };
        let lines = match g.lines.as_slice() {
            [] => String::new(),
            [one] => format!(":{one}"),
            [first, ..] => tr!(":{first} y {} más", ":{first} and {} more", g.count - 1),
        };
        println!(
            "      [{:?}] {} {}{lines}: {}{mark}",
            g.severity, g.rule, g.file, g.message
        );
        if !g.excerpts.is_empty() {
            println!("          {}", g.excerpts.join(" · "));
        }
    }
}

/// Diferencias de unos archivos, línea a línea.
fn print_changes(changes: &[reins_core::ai::FileChange]) {
    for change in changes {
        println!("\n--- {}", change.path);
        if change.diff.is_empty() {
            println!(
                "{}",
                tr!(
                    "(demasiado grande para mostrar la diferencia)",
                    "(too large to show the difference)"
                )
            );
        }
        for line in &change.diff {
            let mark = match line.kind {
                reins_core::diff::LineKind::Added => "+",
                reins_core::diff::LineKind::Removed => "-",
                reins_core::diff::LineKind::Same => " ",
            };
            println!("{mark} {}", line.text);
        }
    }
}

fn scope_id(scope: Scope) -> &'static str {
    match scope {
        Scope::Personal => "personal",
        Scope::Corporate => "corporate",
    }
}

/// Licencia, plugin y commit de una skill, si se sabe algo.
fn provenance_text(p: &library::Provenance) -> Option<String> {
    let commit = p.origin.as_ref().and_then(|o| {
        let commit = o.commit.as_deref()?.get(..7)?;
        Some(format!("{}@{commit}", o.repository()))
    });
    let parts: Vec<String> = [
        p.license
            .as_ref()
            .map(|l| tr!("licencia {l}", "license {l}")),
        p.plugin.as_ref().map(|n| format!("plugin {n}")),
        commit,
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Qué ejecuta, a dónde se conecta y qué puede hacer cada pieza de un plugin.
fn print_details(details: &[library::PartDetail]) {
    for part in details {
        println!("  {} {}:", part.kind, part.name);
        for line in &part.lines {
            println!("      {line}");
        }
    }
}

fn print_import(report: &library::ImportReport) {
    if report.dry_run {
        println!(
            "{}",
            tr!(
                "Vista previa: no se ha escrito nada.\n",
                "Preview: nothing has been written.\n"
            )
        );
        for item in &report.items {
            let action = match item.action {
                ImportAction::Installed => pick("se instalaría", "would be installed"),
                ImportAction::Quarantined => pick("cuarentena", "quarantine"),
                ImportAction::Skipped => pick("se omitiría", "would be skipped"),
            };
            let license = item
                .license
                .as_deref()
                .unwrap_or(pick("sin licencia", "no license"));
            println!("  {action:<14} {} ({license}) — {}", item.name, item.path);
            if let Some(reason) = &item.reason {
                println!("      {reason}");
            }
            print_scan(&item.findings);
        }
        for name in &report.agents_added {
            println!(
                "{}",
                tr!(
                    "  se añadiría    subagente {name}",
                    "  would be added  subagent {name}"
                )
            );
        }
        for name in &report.mcp_added {
            println!(
                "{}",
                tr!(
                    "  se añadiría    MCP {name}",
                    "  would be added  MCP {name}"
                )
            );
        }
        print_details(&report.details);
        for note in &report.notes {
            println!("{}", tr!("nota:          {note}", "note:          {note}"));
        }
        return;
    }
    for name in &report.installed {
        println!("{}", tr!("instalada:     {name}", "installed:     {name}"));
    }
    for id in &report.quarantined {
        println!(
            "{}",
            tr!(
                "cuarentena:    {id} (revísala con `reins library list`)",
                "quarantine:    {id} (review it with `reins library list`)"
            )
        );
    }
    for skipped in &report.skipped {
        println!("omitida:       {} — {}", skipped.name, skipped.reason);
    }
    for name in &report.agents_added {
        println!("{}", tr!("subagente:     {name}", "subagent:      {name}"));
    }
    for name in &report.mcp_added {
        println!("MCP:           {name}");
    }
    print_details(&report.details);
    for note in &report.notes {
        println!("{}", tr!("nota:          {note}", "note:          {note}"));
    }
}

fn print_export(cli: &Cli, report: &bundle::ExportReport) {
    if cli.json {
        print_json(report);
        return;
    }
    println!(
        "{}",
        tr!(
            "Paquete creado: {} ({} skills)",
            "Package created: {} ({} skills)",
            report.file.display(),
            report.skills.len()
        )
    );
    for warning in &report.warnings {
        println!("{}", tr!("aviso: {warning}", "warning: {warning}"));
    }
}

fn print_bundle_import(cli: &Cli, report: &bundle::BundleImport) {
    if cli.json {
        print_json(report);
        return;
    }
    match &report.profile_id {
        Some(id) => println!(
            "{}",
            tr!(
                "Perfil importado: {id} (actívalo con `reins profile activate {id}`)",
                "Profile imported: {id} (activate it with `reins profile activate {id}`)"
            )
        ),
        None => {
            let version = report
                .version
                .as_deref()
                .unwrap_or(pick("sin versión", "no version"));
            match &report.previous_version {
                Some(prev) => println!(
                    "{}",
                    tr!(
                        "Política corporativa importada: {version} (antes {prev}).",
                        "Corporate policy imported: {version} (previously {prev})."
                    )
                ),
                None => println!(
                    "{}",
                    tr!(
                        "Política corporativa importada: {version}.",
                        "Corporate policy imported: {version}."
                    )
                ),
            }
        }
    }
    print_import(&report.skills);
    if !report.missing_env.is_empty() {
        println!(
            "{}",
            tr!(
                "Variables de entorno necesarias sin definir: {}",
                "Required environment variables not defined: {}",
                report.missing_env.join(", ")
            )
        );
    }
}

/// Imprime un valor como JSON legible.
fn print_json<T: serde::Serialize>(value: &T) {
    match serde_json::to_string_pretty(value) {
        // JSON ya escapa los de control, y otro formato lo rompería.
        Ok(text) => std::println!("{text}"),
        Err(err) => eprintln!(
            "{}",
            tr!(
                "error: no se pudo serializar: {err}",
                "error: could not serialize: {err}"
            )
        ),
    }
}

/// Pide confirmación por la entrada estándar. Solo un sí, en español o en inglés, confirma.
fn confirm(question: &str) -> Result<bool> {
    print!("{question} {} ", pick("[s/N]", "[y/N]"));
    std::io::stdout().flush().ok();
    let mut answer = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut answer)
        .map_err(|e| reins_core::Error::io(std::path::Path::new("<stdin>"), e))?;
    let answer = answer.trim().to_lowercase();
    Ok(["s", "si", "sí", "y", "yes"].contains(&answer.as_str()))
}

/// Código 2 si hay errores de validación.
fn exit_for(findings: &[Finding]) -> ExitCode {
    if findings.iter().any(|f| f.level == Level::Error) {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

fn print_findings(findings: &[Finding]) {
    if findings.is_empty() {
        println!(
            "{}",
            tr!("Validación: sin hallazgos", "Validation: no findings")
        );
        return;
    }
    println!("{}", tr!("Validación:", "Validation:"));
    for f in findings {
        let level = match f.level {
            Level::Error => "ERROR",
            Level::Warning => pick("aviso", "warning"),
            Level::Info => "info",
        };
        let provider = f
            .provider
            .map(|p| format!("[{}] ", p.id()))
            .unwrap_or_default();
        println!("  {level:<5} {provider}{}: {}", f.subject, f.message);
    }
}

fn print_status(status: &reins_core::Status) {
    println!("Reins {}", status.version);
    println!(
        "{}",
        tr!("Datos: {}", "Data: {}", status.paths.reins_home.display())
    );
    println!(
        "{}",
        tr!(
            "Perfil activo: {}",
            "Active profile: {}",
            status
                .active_profile
                .as_ref()
                .map(|(id, name)| format!("{name} ({id})"))
                .unwrap_or_else(|| pick("ninguno", "none").into())
        )
    );
    println!(
        "{}",
        tr!(
            "Política corporativa: {}",
            "Corporate policy: {}",
            status.policy.as_deref().unwrap_or(pick("ninguna", "none"))
        )
    );
    println!(
        "{}",
        tr!(
            "Biblioteca: {} skills, {} en cuarentena · Seguridad: {:?}{}",
            "Library: {} skills, {} in quarantine · Security: {:?}{}",
            status.library.skills,
            status.library.quarantine,
            status.security.level,
            if status.security.agent_review {
                pick(" con revisión por agente", " with agent review")
            } else {
                ""
            }
        )
    );
    println!();
    for inv in &status.inventories {
        let detected = status
            .detections
            .iter()
            .find(|d| d.provider == inv.provider)
            .is_some_and(|d| d.detected());
        println!(
            "{} ({})",
            inv.provider.id(),
            if detected {
                pick("detectado", "detected")
            } else {
                pick("no detectado", "not detected")
            }
        );
        println!(
            "{}",
            tr!(
                "  modelo:      {}",
                "  model:       {}",
                inv.model.as_deref().unwrap_or("—")
            )
        );
        let list = |items: &[reins_core::inventory::Item]| {
            if items.is_empty() {
                "—".to_string()
            } else {
                items
                    .iter()
                    .map(|i| match i.owner {
                        reins_core::inventory::Owner::Reins => format!("{}*", i.name),
                        reins_core::inventory::Owner::External => i.name.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        println!(
            "{}",
            tr!("  subagentes:  {}", "  subagents:   {}", list(&inv.agents))
        );
        println!("  skills:      {}", list(&inv.skills));
        println!("  mcp:         {}", list(&inv.mcp));
        println!(
            "  hooks:       {}",
            if inv.hooks.is_empty() {
                "—".into()
            } else {
                inv.hooks.join(", ")
            }
        );
        println!(
            "  plugins:     {}",
            if inv.plugins.is_empty() {
                "—".into()
            } else {
                inv.plugins.join(", ")
            }
        );
        for problem in &inv.problems {
            println!(
                "{}",
                tr!("  problema:    {problem}", "  problem:     {problem}")
            );
        }
    }
    println!(
        "{}",
        tr!("\n(* = gestionado por Reins)", "\n(* = managed by Reins)")
    );
    let providers: Vec<&str> = status.providers.iter().map(|p| p.id()).collect();
    println!(
        "{}",
        tr!(
            "\nProviders de destino: {}",
            "\nTarget providers: {}",
            if providers.is_empty() {
                pick("ninguno", "none").into()
            } else {
                providers.join(", ")
            }
        )
    );
    let eff = &status.effective;
    println!(
        "{}",
        tr!(
            "Efectiva: {} subagentes, {} MCP, {} skills, {} bloques de instrucciones, {} anulaciones",
            "Effective: {} subagents, {} MCP, {} skills, {} instruction blocks, {} \
             overrides",
            eff.agents.len(),
            eff.mcp.len(),
            eff.skills.len(),
            eff.instructions.len(),
            eff.overrides.len()
        )
    );
    if !status.conflicts.is_empty() {
        println!("\nConflictos:");
        print_conflicts(&status.conflicts);
    }
    for o in &eff.overrides {
        println!(
            "{}",
            tr!(
                "  anulado {}: personal {} → corporativo {}",
                "  overridden {}: personal {} → corporate {}",
                o.subject,
                o.personal,
                o.corporate
            )
        );
    }
    println!();
    print_findings(&status.findings);
}

fn print_plan(plan: &Plan) {
    print_findings(&plan.findings);
    for o in &plan.effective.overrides {
        println!(
            "{}",
            tr!(
                "  anulado {}: se aplica el valor corporativo",
                "  overridden {}: the corporate value is applied",
                o.subject
            )
        );
    }
    println!();
    if plan.ops.is_empty() {
        println!(
            "{}",
            tr!(
                "Sin operaciones: no hay nada declarado ni gestionado.",
                "No operations: nothing is declared or managed."
            )
        );
        return;
    }
    println!("Plan:");
    for op in &plan.ops {
        let kind = match op.op {
            OpKind::Create => pick("crear", "create"),
            OpKind::Update => pick("actualizar", "update"),
            OpKind::Unchanged => pick("sin cambios", "no changes"),
            OpKind::Remove => pick("quitar", "remove"),
            OpKind::Conflict => pick("CONFLICTO", "CONFLICT"),
        };
        println!(
            "  {kind:<11} [{}] {} — {}",
            op.provider.id(),
            op.label,
            op.path.display()
        );
        if let Some(reason) = &op.reason {
            println!("              {reason}");
        }
    }
    println!(
        "{}",
        tr!(
            "\n{} cambios{}",
            "\n{} changes{}",
            plan.changes(),
            if plan.can_apply() {
                ""
            } else {
                pick(
                    "; no se puede aplicar hasta resolver conflictos y errores",
                    "; cannot be applied until conflicts and errors are resolved",
                )
            }
        )
    );
}

/// `reins drift`: enseña la diferencia y, si se confirma, toma la decisión sobre lo que se vio.
fn run_drift(paths: &Paths, cmd: &DriftCmd) -> Result<ExitCode> {
    let show = |id: &str| -> Result<reins_core::problems::Comparison> {
        let seen = reins_core::compare_target(paths, id)?;
        println!("{} · {}", seen.label, seen.path.display());
        println!(
            "{}",
            tr!(
                "(- en el disco, + lo que escribe Reins)",
                "(- on disk, + what Reins writes)"
            )
        );
        for line in
            reins_core::diff::diff_lines(&seen.current, seen.reins.as_deref().unwrap_or_default())
        {
            let mark = match line.kind {
                reins_core::diff::LineKind::Added => "+",
                reins_core::diff::LineKind::Removed => "-",
                reins_core::diff::LineKind::Same => " ",
            };
            println!("{mark} {}", line.text);
        }
        Ok(seen)
    };
    // Los ids de `reins problems` llevan delante el tipo de problema.
    let target = |id: &str| {
        id.strip_prefix("drift:")
            .or(id.strip_prefix("unmanaged:"))
            .unwrap_or(id)
            .to_string()
    };
    let done = match cmd {
        DriftCmd::TakeOver { id, yes } => {
            let id = target(id);
            let seen = show(&id)?;
            let accepted =
                *yes || confirm(pick("¿Usar la versión de Reins?", "Use Reins' version?"))?;
            if accepted {
                reins_core::take_over(paths, &id, &seen.sha256)?;
            }
            accepted
        }
        DriftCmd::Claim { id, yes } => {
            let id = target(id);
            let seen = show(&id)?;
            let accepted =
                *yes || confirm(pick("¿Usar la versión de Reins?", "Use Reins' version?"))?;
            if accepted {
                reins_core::claim_unmanaged(paths, &id, &seen.sha256)?;
            }
            accepted
        }
        DriftCmd::Forget { id, yes } => {
            let id = target(id);
            let accepted = *yes
                || confirm(&tr!(
                    "¿Dejar de gestionar {id}? El archivo no se toca.",
                    "Stop managing {id}? The file is not touched."
                ))?;
            if accepted {
                reins_core::forget_managed(paths, &id)?;
                println!(
                    "{}",
                    tr!(
                        "Reins ya no gestiona {id}.",
                        "Reins no longer manages {id}."
                    )
                );
                return Ok(ExitCode::SUCCESS);
            }
            accepted
        }
    };
    println!(
        "{}",
        if done {
            pick(
                "Hecho. El disco no ha cambiado todavía: `reins apply` lo guarda en el respaldo y lo sustituye.",
                "Done. The disk has not changed yet: `reins apply` saves it in the backup and \
                 replaces it.",
            )
        } else {
            pick("No se ha cambiado nada.", "Nothing was changed.")
        }
    );
    Ok(ExitCode::SUCCESS)
}

/// Agente que revisa: el pedido o el que corresponde según los ajustes.
fn reviewer(paths: &Paths, asked: Option<Provider>) -> Result<Provider> {
    if let Some(agent) = asked {
        return Ok(agent);
    }
    let choice = reins_core::reviewer_choice(paths)?;
    choice.agent.ok_or_else(|| {
        reins_core::Error::Refused(match choice.missing {
            Some(fixed) => tr!(
                "la política fija {} como revisor y no está instalado",
                "the policy sets {} as reviewer and it is not installed",
                fixed.id()
            ),
            None => pick(
                "no hay ningún agente instalado que pueda revisar",
                "no installed agent can review",
            )
            .into(),
        })
    })
}

/// Prueba los clientes de los problemas `not_loaded`: su evidencia solo existe tras probar.
fn probes_for(paths: &Paths, ids: &[String]) -> Result<Vec<reins_core::verify::Report>> {
    let mut out = Vec::new();
    for provider in Provider::ALL {
        let prefix = format!("not_loaded:{}:", provider.id());
        if ids.iter().any(|id| id.starts_with(&prefix)) {
            eprintln!("{}", tr!("Probando {}…", "Testing {}…", provider.id()));
            out.push(reins_core::verify(paths, provider, &Cancel::default())?);
        }
    }
    Ok(out)
}

/// Imprime los problemas: primero los que impiden aplicar, con su id y lo que se puede hacer.
fn print_problems(problems: &[reins_core::problems::Problem]) {
    if problems.is_empty() {
        println!("{}", tr!("Sin problemas.", "No problems."));
        return;
    }
    let (blocking, warnings): (Vec<_>, Vec<_>) =
        problems.iter().partition(|p| p.level == Level::Error);
    for (title, list) in [
        (pick("Impiden aplicar", "Prevent applying"), blocking),
        (pick("Avisos", "Warnings"), warnings),
    ] {
        if list.is_empty() {
            continue;
        }
        println!("{title}:");
        for p in list {
            println!("  {}", p.message);
            if let Some(note) = &p.note {
                println!("    {note}");
            }
            println!("    id: {}", p.id);
            let actions: Vec<&str> = p.actions.iter().map(|a| a.label.as_str()).collect();
            println!(
                "{}",
                tr!("    puedes: {}", "    you can: {}", actions.join(" · "))
            );
        }
    }
    println!(
        "{}",
        tr!(
            "\nPide ayuda con `reins assistant --agent <claude|codex> --problem <id>`.",
            "\nAsk for help with `reins assistant --agent <claude|codex> --problem <id>`."
        )
    );
}

/// Dice qué contenido de los clientes se envía al agente, antes de enviarlo.
fn print_evidence(evidence: &reins_core::evidence::Evidence, agent: Provider) {
    for source in &evidence.sources {
        match &source.withheld {
            Some(why) => println!(
                "{}",
                tr!(
                    "No se envía {}: {why}.",
                    "{} is not sent: {why}.",
                    source.path.display()
                )
            ),
            None => println!(
                "{}",
                tr!(
                    "Se envía a {}: {} ({}), con {} valor(es) oculto(s).",
                    "{} is sent: {} ({}), with {} hidden value(s).",
                    agent.id(),
                    source.label,
                    source.path.display(),
                    source.hidden
                )
            ),
        }
    }
}

/// Imprime cómo quedó un problema tras guardar.
fn print_check(check: &reins_core::problems::Check) {
    use reins_core::problems::Outcome;
    let state = match check.outcome {
        Outcome::Resolved => pick("Resuelto", "Resolved"),
        Outcome::NeedsApply => pick("Falta aplicar", "Not applied yet"),
        Outcome::NeedsProbe => pick("Falta volver a probar", "Needs another test"),
        Outcome::Pending => pick("Sigue pendiente", "Still pending"),
    };
    match &check.message {
        Some(message) => println!("{state}: {message}"),
        None => println!("{state}: {}", check.id),
    }
}

/// Imprime la opinión de un agente sobre una skill.
fn print_review(review: &reins_core::ai::AgentReview) {
    println!(
        "{}",
        tr!(
            "Recomendación: {:?}",
            "Recommendation: {:?}",
            review.recommendation
        )
    );
    println!("{}", tr!("Resumen: {}", "Summary: {}", review.summary));
    println!(
        "{}",
        tr!(
            "Telemetría: {} · Red: {}",
            "Telemetry: {} · Network: {}",
            review.telemetry,
            review.network
        )
    );
    for risk in &review.risks {
        println!("  [{}] {}: {}", risk.severity, risk.file, risk.description);
    }
}

/// Imprime conflictos: qué pasa, cómo resolverlo y la evidencia.
fn print_conflicts(conflicts: &[reins_core::conflicts::Conflict]) {
    for c in conflicts {
        println!("  ⚠ {}", c.message);
        println!("    → {}", c.hint);
        for d in &c.detail {
            println!("      {d}");
        }
    }
}

/// Imprime lo que hizo el guardado de archivos y acciones del asistente.
fn print_save_report(report: &reins_core::actions::SaveReport) {
    if report.files > 0 {
        println!(
            "{}",
            tr!(
                "Archivos escritos: {}{}.",
                "Files written: {}{}.",
                report.files,
                report
                    .backup
                    .as_ref()
                    .map(|b| tr!("; respaldo en {}", "; backup in {}", b.display()))
                    .unwrap_or_default()
            )
        );
    }
    if report.policy_archived {
        println!(
            "{}",
            tr!(
                "Se archivó una versión de la política.",
                "A version of the policy was archived."
            )
        );
    }
    for done in &report.done {
        println!("{}", tr!("Hecho: {done}", "Done: {done}"));
    }
    if let Some(failed) = &report.failed {
        println!(
            "{}",
            tr!(
                "Falló (las siguientes no se hicieron): {failed}",
                "Failed (the following ones were not done): {failed}"
            )
        );
    }
    if report.apply_requested {
        println!(
            "{}",
            tr!(
                "Pediste aplicar: revisa con `reins plan` y aplica con `reins apply`.",
                "You asked to apply: review with `reins plan` and apply with `reins apply`."
            )
        );
    }
}

/// Imprime la respuesta del asistente con su propuesta y el análisis del núcleo.
fn print_reply(reply: &reins_core::ai::ChatReply) {
    println!("{}", reply.reply);
    for file in &reply.files {
        println!(
            "{}",
            tr!(
                "\nCambios en {} {} ({}):",
                "\nChanges in {} {} ({}):",
                file.area.id(),
                file.target,
                file.location
            )
        );
        for change in &file.changes {
            println!("  ~ {}", change.path);
            for line in change
                .diff
                .iter()
                .filter(|l| l.kind != reins_core::diff::LineKind::Same)
            {
                let mark = if line.kind == reins_core::diff::LineKind::Added {
                    "+"
                } else {
                    "-"
                };
                println!("    {mark} {}", line.text);
            }
        }
        for warning in &file.warnings {
            println!("{}", tr!("  aviso: {warning}", "  warning: {warning}"));
        }
        for problem in &file.problems {
            println!("{}", tr!("  problema: {problem}", "  problem: {problem}"));
        }
    }
    if !reply.actions.is_empty() {
        println!("\nAcciones:");
        for action in &reply.actions {
            println!("  - {}", action.summary);
            for problem in &action.problems {
                println!(
                    "{}",
                    tr!("    problema: {problem}", "    problem: {problem}")
                );
            }
        }
    }
    let Some(proposal) = &reply.proposal else {
        return;
    };
    println!("\nPropuesta ({}):", proposal.agent.id());
    for change in &proposal.changes {
        let mark = match change.op {
            reins_core::changes::Op::Added => "+",
            reins_core::changes::Op::Removed => "-",
            reins_core::changes::Op::Changed => "~",
        };
        println!("  {mark} {}", change.text);
    }
    for problem in &proposal.problems {
        println!("{}", tr!("  problema: {problem}", "  problem: {problem}"));
    }
    if let Some(error) = &reply.analysis_error {
        println!(
            "{}",
            tr!(
                "\nNo se pudo analizar: {error}",
                "\nCould not analyze: {error}"
            )
        );
    }
    let Some(analysis) = &reply.analysis else {
        return;
    };
    println!(
        "{}",
        tr!("\nArchivos que cambiarían:", "\nFiles that would change:")
    );
    for file in &analysis.files {
        println!(
            "  {:?} {} ({})",
            file.op,
            file.path.display(),
            file.provider.id()
        );
    }
    for (title, list) in [
        (
            pick("Conflictos que resuelve", "Conflicts it resolves"),
            &analysis.resolved,
        ),
        (
            pick("Conflictos que introduce", "Conflicts it introduces"),
            &analysis.introduced,
        ),
        (
            pick("Conflictos que siguen", "Conflicts that remain"),
            &analysis.remaining,
        ),
    ] {
        if !list.is_empty() {
            println!("\n{title}:");
            print_conflicts(list);
        }
    }
    for skill in &analysis.security {
        println!(
            "{}",
            tr!(
                "\nSeguridad de {} ({}): {}",
                "\nSecurity of {} ({}): {}",
                skill.name,
                skill.state,
                if skill.needs_decision {
                    pick("requiere tu decisión", "needs your decision")
                } else {
                    pick("nada que decidir", "nothing to decide")
                }
            )
        );
        for f in &skill.findings {
            println!("  {:?} {}: {}", f.severity, f.file, f.message);
        }
    }
    if analysis.hypothetical {
        println!(
            "{}",
            tr!(
                "\n(El perfil no está activo: el análisis supone que lo activarías.)",
                "\n(The profile is not active: the analysis assumes you would activate it.)"
            )
        );
    }
}

// Lo que prueban (el `PATH` dentro de WSL) solo existe en Unix.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn windows_drives_leave_the_wsl_search_path() {
        let path = std::ffi::OsString::from("/home/u/.local/bin:/mnt/c/Users/u/npm:/usr/bin");
        assert_eq!(
            without_windows_dirs(path),
            Some(std::ffi::OsString::from("/home/u/.local/bin:/usr/bin"))
        );
        assert_eq!(without_windows_dirs("/mnt/c/Windows".into()), None);
    }
}

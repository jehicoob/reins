//! Ayuda del CLI en inglés.
//!
//! La ayuda sale de los comentarios `///` de los subcomandos, en español. [`localized`] la
//! recorre y la cambia por la de [`EN`]; una prueba comprueba que no falta ni sobra ninguna.

use clap::Command;
use reins_core::i18n::{Lang, lang};

/// Textos de la ayuda, como los deja clap: en una línea y sin el punto final.
const EN: &[(&str, &str)] = &[
    (
        "Configura y gobierna los harnesses de agentes (Claude Code, Codex) desde capas corporativa y personal",
        "Configures and governs agent harnesses (Claude Code, Codex) from a corporate and a personal layer",
    ),
    (
        "Directorio personal alternativo (ignora REINS_HOME, CLAUDE_CONFIG_DIR y CODEX_HOME). Útil para ensayar sin tocar la configuración real",
        "Alternative home directory (ignores REINS_HOME, CLAUDE_CONFIG_DIR and CODEX_HOME). Useful to rehearse without touching the real configuration",
    ),
    ("Salida en JSON", "JSON output"),
    (
        "Busca los clientes con el entorno de la shell de inicio del usuario (`$SHELL -ilc`), como si se abrieran desde una terminal. Lo usa el puente WSL (spec 21): `wsl.exe` lanza el proceso con un `PATH` mínimo y sin los `claude` o `codex` instalados con npm, fnm o nvm. En Windows no tiene efecto",
        "Looks for the clients with the environment of the user's login shell (`$SHELL -ilc`), as if they were opened from a terminal. Used by the WSL bridge (spec 21): `wsl.exe` starts the process with a minimal `PATH` and without the `claude` or `codex` installed with npm, fnm or nvm. It has no effect on Windows",
    ),
    (
        "Detecta Claude Code y Codex: binario, versión y carpeta de configuración",
        "Detects Claude Code and Codex: binary, version and configuration folder",
    ),
    (
        "Muestra inventario, configuración efectiva y validación",
        "Shows the inventory, the effective configuration and the validation",
    ),
    (
        "Calcula los cambios sin escribir nada",
        "Works out the changes without writing anything",
    ),
    (
        "Aplica los cambios con respaldo previo",
        "Applies the changes, with a backup first",
    ),
    ("No pide confirmación", "Does not ask for confirmation"),
    ("Deshace la última aplicación", "Undoes the last apply"),
    (
        "Valida un archivo de capa sin aplicarlo",
        "Validates a layer file without applying it",
    ),
    (
        "Archivo a validar; por defecto, el perfil activo",
        "File to validate; by default, the active profile",
    ),
    ("Gestiona perfiles personales", "Manages personal profiles"),
    (
        "Gestiona la política corporativa",
        "Manages the corporate policy",
    ),
    (
        "Gestiona la biblioteca de skills y la cuarentena",
        "Manages the skill library and the quarantine",
    ),
    (
        "Muestra o cambia los ajustes: seguridad e idioma",
        "Shows or changes the settings: security and language",
    ),
    (
        "Gestiona las variables de entorno que necesita la configuración (nunca muestra valores)",
        "Manages the environment variables the configuration needs (never shows values)",
    ),
    (
        "Adopta la configuración que ya tienen Claude Code y Codex",
        "Adopts the configuration Claude Code and Codex already have",
    ),
    (
        "Prefijo de los nombres que se proponen como corporativos (por ejemplo `acme-`)",
        "Prefix of the names proposed as corporate (for example `acme-`)",
    ),
    (
        "Nombre de la política si hay que crearla",
        "Name of the policy, if it has to be created",
    ),
    (
        "Perfil existente donde guardar lo personal (por defecto se crea «Personal»)",
        "Existing profile where the personal part is saved (by default, “Personal” is created)",
    ),
    (
        "Cambia el destino de un elemento: `id=personal|corporate|ignore` (repetible)",
        "Changes the destination of an item: `id=personal|corporate|ignore` (repeatable)",
    ),
    (
        "Adopta de verdad; sin esta opción solo muestra lo que encontró",
        "Adopts for real; without this option it only shows what it found",
    ),
    (
        "Lista los conflictos entre piezas (skills que se solapan, hooks que se pisan…)",
        "Lists the conflicts between pieces (skills that overlap, hooks that clash…)",
    ),
    (
        "Lista las piezas del catálogo (personal o del corporativo activo)",
        "Lists the pieces of the catalog (personal, or the active corporate one)",
    ),
    (
        "Catálogo del corporativo activo en lugar del personal",
        "Catalog of the active corporate profile instead of the personal one",
    ),
    (
        "Migra al catálogo y a las composiciones (esquema 2), una sola vez y con respaldo. Ocurre solo al cargar; esta orden lo hace explícito y muestra el informe",
        "Migrates to the catalog and the compositions (schema 2), only once and with a backup. It happens by itself on load; this command makes it explicit and shows the report",
    ),
    (
        "Habla con el asistente sobre un perfil (o la política con `--profile @policy`): responde, propone un cambio y muestra su análisis (archivos, conflictos y seguridad)",
        "Talks to the assistant about a profile (or the policy with `--profile @policy`): it answers, proposes a change and shows its analysis (files, conflicts and security)",
    ),
    ("Agente: claude o codex", "Agent: claude or codex"),
    (
        "Perfil a modificar (`@policy` para la política); por defecto, el activo",
        "Profile to change (`@policy` for the policy); by default, the active one",
    ),
    (
        "Permite leer enlaces y buscar en la web (solo lectura)",
        "Allows reading links and searching the web (read-only)",
    ),
    (
        "Skill de la biblioteca o de la cuarentena para que el agente la lea (repetible)",
        "Skill from the library or the quarantine for the agent to read (repeatable)",
    ),
    (
        "Guarda la propuesta si es válida",
        "Saves the proposal if it is valid",
    ),
    (
        "Problema que hay que resolver, con su id de `reins problems` (repetible). Reins reúne la evidencia y oculta los secretos",
        "Problem to resolve, with its id from `reins problems` (repeatable). Reins gathers the evidence and hides the secrets",
    ),
    (
        "Qué quieres cambiar o preguntar, en lenguaje natural. Con `--problem` es opcional",
        "What you want to change or ask, in natural language. Optional with `--problem`",
    ),
    (
        "Lista los problemas de la configuración activa y qué se puede hacer con cada uno. Termina con 2 si alguno impide aplicar",
        "Lists the problems of the active configuration and what can be done about each one. Exits with 2 if any prevents applying",
    ),
    (
        "Decide qué hacer con un archivo que cambió fuera de Reins o que ya existía",
        "Decides what to do with a file that changed outside Reins or that already existed",
    ),
    (
        "Atiende una operación del despachador (puente WSL, spec 21): lee una petición JSON `{\"command\": \"…\", \"args\": {…}}` de la entrada estándar y escribe `{\"ok\": …}` o `{\"error\": \"…\"}` en una línea. Cerrar la entrada estándar cancela los agentes en curso. Termina con 0 salvo si la petición es ilegible (2)",
        "Handles one dispatcher operation (WSL bridge, spec 21): reads a JSON request `{\"command\": \"…\", \"args\": {…}}` from standard input and writes `{\"ok\": …}` or `{\"error\": \"…\"}` on one line. Closing standard input cancels the running agents. Exits with 0 unless the request is unreadable (2)",
    ),
    (
        "Pregunta al agente qué skills, subagentes y MCP tiene cargados y lo compara con lo declarado (verificado, no cargado o ajeno)",
        "Asks the agent which skills, subagents and MCP it has loaded and compares it with what is declared (verified, not loaded or foreign)",
    ),
    (
        "Prueba real de delegación: nombre de un subagente, `codex` (Claude → Codex) u `off` (comprueba que no pueda delegar). Usa una sesión de verdad y tiene coste",
        "Real delegation test: name of a subagent, `codex` (Claude → Codex) or `off` (checks that it cannot delegate). It uses a real session and has a cost",
    ),
    (
        "Sustituye (o quita) el cambio externo por la versión de Reins al aplicar, con respaldo",
        "Replaces (or removes) the external change with Reins' version when applying, with a backup",
    ),
    (
        "Destino, como aparece en `reins problems`",
        "Target, as shown in `reins problems`",
    ),
    (
        "No pide confirmación; sin esta opción enseña antes la diferencia",
        "Does not ask for confirmation; without this option it shows the difference first",
    ),
    (
        "Deja de gestionar un archivo que ya no está en la configuración, sin tocarlo",
        "Stops managing a file that is no longer in the configuration, without touching it",
    ),
    (
        "Usa la versión de Reins donde ya existía algo que no gestionaba, con respaldo",
        "Uses Reins' version where something it did not manage already existed, with a backup",
    ),
    ("Lista los perfiles", "Lists the profiles"),
    ("Muestra un perfil en TOML", "Shows a profile in TOML"),
    ("Identificador", "Identifier"),
    (
        "Crea un perfil vacío o como copia de otro",
        "Creates an empty profile or a copy of another one",
    ),
    ("Nombre visible", "Visible name"),
    ("Perfil del que copiar", "Profile to copy from"),
    (
        "Activa un perfil (no aplica nada hasta `reins apply`)",
        "Activates a profile (applies nothing until `reins apply`)",
    ),
    ("Deja sin perfil activo", "Leaves no profile active"),
    ("Elimina un perfil inactivo", "Deletes an inactive profile"),
    (
        "Exporta un perfil a un paquete `.reins`",
        "Exports a profile to a `.reins` package",
    ),
    ("Archivo de salida", "Output file"),
    (
        "Importa un paquete `.reins` (perfil o política)",
        "Imports a `.reins` package (profile or policy)",
    ),
    ("Archivo `.reins`", "`.reins` file"),
    (
        "Lista los perfiles corporativos",
        "Lists the corporate profiles",
    ),
    (
        "Crea un perfil corporativo vacío y lo activa",
        "Creates an empty corporate profile and activates it",
    ),
    (
        "Activa un perfil corporativo (no aplica nada hasta `reins apply`)",
        "Activates a corporate profile (applies nothing until `reins apply`)",
    ),
    (
        "Deja sin corporativo activo",
        "Leaves no corporate profile active",
    ),
    (
        "Elimina un perfil corporativo inactivo",
        "Deletes an inactive corporate profile",
    ),
    (
        "Muestra la política corporativa activa",
        "Shows the active corporate policy",
    ),
    (
        "Exporta la política a un paquete `.reins`",
        "Exports the policy to a `.reins` package",
    ),
    (
        "Importa una política desde un paquete `.reins`",
        "Imports a policy from a `.reins` package",
    ),
    (
        "Acepta una versión anterior a la activa",
        "Accepts a version earlier than the active one",
    ),
    (
        "Reemplaza la política por el contenido de un archivo TOML (valida y archiva)",
        "Replaces the policy with the content of a TOML file (validates and archives)",
    ),
    (
        "Archivo TOML con la política completa",
        "TOML file with the complete policy",
    ),
    (
        "Lee un paquete sin importarlo: tipo, versión y si sería una degradación",
        "Reads a package without importing it: type, version and whether it would be a downgrade",
    ),
    (
        "Lista las versiones archivadas de la política",
        "Lists the archived versions of the policy",
    ),
    (
        "Compara una versión con otra o, sin segunda, con la política actual",
        "Compares a version with another one or, without a second one, with the current policy",
    ),
    ("Versión de partida", "Starting version"),
    (
        "Versión de llegada (por defecto, la actual)",
        "Target version (by default, the current one)",
    ),
    (
        "Restaura una versión archivada (después revisa y aplica con `plan` y `apply`)",
        "Restores an archived version (then review and apply with `plan` and `apply`)",
    ),
    ("Versión que se restaura", "Version to restore"),
    (
        "Exporta una versión archivada a un paquete `.reins`",
        "Exports an archived version to a `.reins` package",
    ),
    ("Versión que se exporta", "Version to export"),
    (
        "Lista las skills y la cuarentena",
        "Lists the skills and the quarantine",
    ),
    (
        "Importa skills o un plugin desde una carpeta, un .zip o una URL https",
        "Imports skills or a plugin from a folder, a .zip or an https URL",
    ),
    (
        "Carpeta, archivo .zip o URL (incluido un repositorio de GitHub)",
        "Folder, .zip file or URL (including a GitHub repository)",
    ),
    (
        "Perfil al que añadir lo importado",
        "Profile to add the imported items to",
    ),
    (
        "Reemplaza una skill existente con el mismo nombre",
        "Replaces an existing skill with the same name",
    ),
    (
        "Nombre nuevo (si se importa una única skill)",
        "New name (if a single skill is imported)",
    ),
    (
        "Importa a la biblioteca corporativa y añade a la política",
        "Imports into the corporate library and adds it to the policy",
    ),
    (
        "Muestra qué pasaría con cada skill, sin escribir nada",
        "Shows what would happen to each skill, without writing anything",
    ),
    (
        "Importa solo estas skills, por nombre o carpeta (separadas por comas o repetido)",
        "Imports only these skills, by name or folder (separated by commas or repeated)",
    ),
    (
        "Deja fuera estas skills, por nombre o carpeta",
        "Leaves out these skills, by name or folder",
    ),
    (
        "No añade los subagentes ni los MCP de los plugins",
        "Does not add the subagents or the MCP servers of the plugins",
    ),
    (
        "Comprueba qué skills importadas de GitHub tienen una versión nueva",
        "Checks which skills imported from GitHub have a new version",
    ),
    (
        "Muestra los cambios de la versión nueva de una skill y la instala si se confirma",
        "Shows the changes in the new version of a skill and installs it if confirmed",
    ),
    ("Nombre de la skill", "Name of the skill"),
    (
        "La busca en la biblioteca corporativa",
        "Looks for it in the corporate library",
    ),
    ("Instala sin preguntar", "Installs without asking"),
    (
        "Acepta perder los cambios propios",
        "Accepts losing the changes of its own",
    ),
    (
        "Pide a un agente un resumen de lo que cambia y sus riesgos; no instala nada",
        "Asks an agent for a summary of what changes and its risks; installs nothing",
    ),
    (
        "Agente del resumen; por defecto, el revisor de los ajustes",
        "Agent for the summary; by default, the reviewer in the settings",
    ),
    (
        "Aprueba uno o varios elementos en cuarentena",
        "Approves one or more items in quarantine",
    ),
    ("Identificadores de la cuarentena", "Quarantine identifiers"),
    (
        "Motivo, que se guarda con la decisión",
        "Reason, saved with the decision",
    ),
    (
        "Rechaza y borra un elemento en cuarentena",
        "Rejects and deletes an item in quarantine",
    ),
    ("Identificador de la cuarentena", "Quarantine identifier"),
    (
        "Pide a un agente que revise uno o varios elementos en cuarentena, uno por uno",
        "Asks an agent to review one or more items in quarantine, one by one",
    ),
    (
        "Agente: claude o codex; por defecto, el revisor de los ajustes",
        "Agent: claude or codex; by default, the reviewer in the settings",
    ),
    (
        "Pide a un agente una versión limpia y la aplica si se confirma",
        "Asks an agent for a clean version and applies it if confirmed",
    ),
    (
        "Qué quieres quitar o cambiar",
        "What you want to remove or change",
    ),
    (
        "Aplica la propuesta sin preguntar",
        "Applies the proposal without asking",
    ),
    (
        "Elimina una skill personal que nadie usa",
        "Removes a personal skill nobody uses",
    ),
    (
        "Lista las variables necesarias y si están definidas",
        "Lists the variables needed and whether they are defined",
    ),
    (
        "Guarda el valor de una variable; se lee de la entrada estándar",
        "Saves the value of a variable; it is read from standard input",
    ),
    ("Nombre de la variable", "Name of the variable"),
    (
        "Quita una variable del almacén",
        "Removes a variable from the store",
    ),
    (
        "Usa un archivo `.env` existente como almacén",
        "Uses an existing `.env` file as the store",
    ),
    (
        "Archivo `.env` con permisos 0600",
        "`.env` file with 0600 permissions",
    ),
    (
        "Muestra la línea que debe cargar tu shell",
        "Shows the line your shell must load",
    ),
    (
        "Muestra la seguridad efectiva, qué fija la política y el idioma",
        "Shows the effective security, what the policy sets and the language",
    ),
    (
        "Cambia un ajuste: level, allow_scripts, allow_network, allowed_domains, agent_review, reviewer, language",
        "Changes a setting: level, allow_scripts, allow_network, allowed_domains, agent_review, reviewer, language",
    ),
    ("Nombre del ajuste", "Name of the setting"),
    (
        "Valor (true/false, strict/standard/permissive, claude/codex, dominios separados por comas o es/en/system)",
        "Value (true/false, strict/standard/permissive, claude/codex, domains separated by commas or es/en/system)",
    ),
];

/// Nombre del valor de `--set` en `reins adopt`.
const SET_VALUE: (&str, &str) = ("ID=DESTINO", "ID=DESTINATION");

/// Traducción de un texto; el original si no está en la tabla.
fn english(text: &str) -> &str {
    let found = EN.iter().find(|(es, _)| *es == text);
    found.map_or(text, |(_, en)| en)
}

/// `command` con la ayuda en el idioma actual.
pub fn localized(command: Command) -> Command {
    match lang() {
        Lang::Es => command,
        Lang::En => translate(command),
    }
}

fn translate(mut command: Command) -> Command {
    if let Some(about) = command.get_about().map(ToString::to_string) {
        command = command.about(english(&about).to_owned());
    }
    command
        .mut_args(|mut arg| {
            if let Some(help) = arg.get_help().map(ToString::to_string) {
                arg = arg.help(english(&help).to_owned());
            }
            if arg.get_value_names().is_some_and(|n| n == [SET_VALUE.0]) {
                arg = arg.value_name(SET_VALUE.1);
            }
            arg
        })
        .mut_subcommands(translate)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use clap::CommandFactory;

    use super::*;

    fn texts(command: &Command, out: &mut BTreeSet<String>) {
        out.extend(command.get_about().map(ToString::to_string));
        let helps = command.get_arguments().filter_map(|a| a.get_help());
        out.extend(helps.map(ToString::to_string));
        command.get_subcommands().for_each(|c| texts(c, out));
    }

    #[test]
    fn every_help_text_is_translated() {
        let mut used = BTreeSet::new();
        texts(&crate::Cli::command(), &mut used);
        let known: BTreeSet<String> = EN.iter().map(|(es, _)| es.to_string()).collect();
        let missing: Vec<_> = used.difference(&known).collect();
        let unused: Vec<_> = known.difference(&used).collect();
        assert!(missing.is_empty(), "sin traducir: {missing:#?}");
        assert!(unused.is_empty(), "ya no se usan: {unused:#?}");

        let mut english = BTreeSet::new();
        texts(&translate(crate::Cli::command()), &mut english);
        assert!(english.is_disjoint(&used));
        let help = translate(crate::Cli::command())
            .find_subcommand_mut("adopt")
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(help.contains("--set <ID=DESTINATION>"), "{help}");
    }
}

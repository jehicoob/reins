# Reins

[Español](README.md) · **English**

A desktop app and CLI to **configure and govern AI agent harnesses** (Claude Code and Codex) from
profiles: a **corporate policy**, which always wins, and one **active personal profile**.

![The Reins canvas: the main agent connected to its instructions, subagents, MCP servers, skills and hooks](docs/img/reins.en.png)

> For macOS, Windows (including WSL2) and Linux. The specification is in
> [`docs/spec/`](docs/spec/README.md) and the changes are in [CHANGELOG.md](CHANGELOG.md), both in
> Spanish.
>
> A personal open source project with no support commitment: issues and pull requests are welcome,
> but may take a while to get an answer.

## Install

Download the installer for your platform from
[Releases](https://github.com/jehicoob/reins/releases/latest). The app updates itself with signed
packages. It is not signed by Apple or Microsoft yet, so the first time you have to open it by hand:

- **macOS:** open it once, then go to System Settings › Privacy & Security and choose “Open Anyway”.
- **Windows:** in the SmartScreen notice, choose “More info” and then “Run anyway”.

## What it does

- **Profiles**: named configurations (instructions, models, delegation, subagents, MCP servers and
  skills). You can create, duplicate, activate, export and import them as `.reins` packages.
- **Corporate policy**: imported and exported like a profile. It is always active, wins any clash
  and can lock the security settings.
- **Policy versions**: every change is archived with its skills. You can compare, restore and export
  them, and Reins warns you before importing an older one.
- **Skill library**: import from a folder, a `.zip`, a URL or a GitHub repository, and also Claude
  Code plugins, one or several at a time. A preview shows what is inside before anything is written,
  and each skill keeps its license and origin.
- **New versions**: checks GitHub for newer versions of your skills, shows the changes and protects
  the ones you made.
- **Layered validation**: structure, automatic rules (scripts, network, telemetry, credentials,
  obfuscation, destructive commands, agent manipulation) and an optional review by an agent. Anything
  doubtful stays in **quarantine** until you decide, and the agent can propose a clean version. Reins
  remembers what you accepted, and why, for as long as the files stay the same.
- **Visual editing**: forms for everything, with TOML as the advanced view. Adopted subagents are
  read from their native files, and MCP servers show what will be written for each client.
- **File browser**: see the contents of skills and subagents (tree, formatted Markdown, code) and
  open them in your system's file manager.
- **Canvas**: the structure of the harness as an interactive graph you can move, inspect, expand,
  see by layers or as a list. Only the exceptions are marked. “Test” checks what each client says it
  has loaded.
- **An assistant that investigates**: a conversation with Claude Code or Codex. Each proposal comes
  with its analysis (files that would change, conflicts it resolves or introduces, skill security)
  and with rules you can configure and the policy can lock.
- **Conflicts**: warns you when two skills or subagents overlap, two hooks run on the same event
  (including those Reins does not manage), MCP servers are duplicated or a delegation points to a
  subagent that does not exist.
- **Problems with a way out**: every error, file changed outside Reins, missing variable or missing
  program offers something to do. When there is a decision to make, the assistant gets the evidence
  with the secrets hidden, and Reins then checks whether it was solved.
- **Visible inheritance**: each model and effort shows the value actually used and where it comes
  from. Delegation is explained with a diagram and tested with a real session.
- **Adoption**: reads your current Claude Code and Codex configuration, splits it between the
  personal profile and the corporate policy, and takes over without rewriting anything.
- **Environment variables**: finds the ones your MCP servers and skills need, warns about the missing
  ones and keeps the values in a private file (for example, the `.env` your shell already loads).
- **Programs**: warns about the ones your MCP servers and hooks need and are not installed.
- **Client privacy**: turns off Claude Code and Codex telemetry and reports from the profile or the
  policy.
- **Hooks**: manages its own in both clients without touching those of other tools.
- **Plan, apply and roll back**: translates the profile to each client's format, never overwrites
  what is not its own, detects drift and keeps a backup before writing.
- **Spanish and English**: the app, the CLI and the errors follow your system's language or the one
  you choose in Settings, where the theme and the interface size are too.

Agents only return text: they cannot use tools or write configuration.

## Using the CLI

```bash
reins status | plan | apply | rollback        # state, changes, apply, roll back
reins profile list | create <name> | activate <id> | export <id> <file> | import <file>
reins policy show | save <file.toml> | import <file> [--allow-downgrade] | export <file> | inspect <file>
reins policy history | diff <id> [<id>] | restore <id> | export-version <id> <file>
reins problems                                # what is wrong and what can be done
reins drift take-over | forget | claim <id> [--yes]   # without --yes it only shows the difference
reins library list | add <folder|zip|url> [--profile <id>] | approve <id>… [--reason <why>] | reject <id>
reins library add <source> --dry-run          # preview; --only, --exclude and --skills-only choose
reins library outdated | update <name> [--explain]   # new versions, with their changes or a summary
reins library review <id>… --agent claude     # the agent's opinion on something in quarantine
reins library clean <id> --agent codex        # a clean-up proposal, with confirmation
reins settings show | set <setting> <value>   # for example: set language es
reins adopt [--corporate-prefix acme-] [--set id=destination] [--apply]
reins env list | set <NAME> | unset <NAME> | use-file <file> | shell
reins assistant --agent claude "add a reviewer subagent with sonnet" [--save]
reins assistant --problem <id>       # the assistant gets the evidence for that problem
reins verify --agent codex           # what the client says it has loaded, against what is declared
reins verify --agent claude --delegation browser-tester   # real delegation test (off, codex)
echo '{"command":"list_profiles"}' | reins rpc   # one app operation as JSON (WSL bridge)
```

Every command accepts `--json`, and `--home <dir>` to work on a trial folder without touching your
real configuration. Reins keeps its data in `~/.config/reins/` (or in `$REINS_HOME`).

## Desktop app

To open it against a trial folder, set `REINS_SANDBOX_HOME`.

## Build

You need Rust (the version is pinned in `rust-toolchain.toml`), Node with pnpm and, on macOS, the
Xcode command line tools.

```bash
cargo build -p reins-core                 # CLI in target/debug/reins
cd app && pnpm install --frozen-lockfile
pnpm tauri dev                            # app in development mode
pnpm tauri build                          # packaged app
```

## Tests

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && pnpm typecheck && pnpm build
```

The visual tests and the checks with real agents are described in
[docs/PRUEBAS.md](docs/PRUEBAS.md), and releases, secrets and app updates in
[docs/DISTRIBUCION.md](docs/DISTRIBUCION.md), both in Spanish.

## License

Reins is dual licensed, at your option: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Unless
you state otherwise, any contribution you submit for inclusion is licensed the same way, with no
additional terms.

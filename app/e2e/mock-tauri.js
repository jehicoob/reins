// Sustituto del puente IPC de Tauri para la prueba visual en navegador.
// Responde con datos JSON generados por el CLI real (generate-fixtures.sh). Las respuestas
// de los agentes son simuladas: la invocación real de Claude Code y Codex se verifica con
// el CLI. Solo se carga desde e2e/index.html, nunca en producción.
(function () {
  // Errores de JavaScript desde la carga: los pasos de `wksteps.swift` los leen al final.
  window.__JS_ERRORS__ = [];
  window.addEventListener("error", (e) => window.__JS_ERRORS__.push(String(e.message)));
  window.addEventListener("unhandledrejection", (e) => window.__JS_ERRORS__.push(`promesa: ${String(e.reason)}`));
  const cache = {};
  const load = async (name) => {
    // `?fixtures=real` usa los datos del equipo (generate-real-fixtures.sh, fuera de git).
    const dir = query.get("fixtures") === "real" ? "fixtures-real" : language().effective === "en" ? "fixtures-en" : "fixtures";
    if (!cache[name]) cache[name] = await fetch(`/e2e/${dir}/${name}.json`).then((r) => r.json());
    return structuredClone(cache[name]);
  };
  // Datos de ejemplo en inglés (mock-en.js): se traducen al salir, también los errores.
  const localized = (value) => {
    if (language().effective !== "en" || value === undefined) return value;
    let text = JSON.stringify(value);
    for (const [es, en] of window.__MOCK_EN__) text = text.replaceAll(JSON.stringify(es).slice(1, -1), JSON.stringify(en).slice(1, -1));
    return JSON.parse(text);
  };
  // `?lang=en` es el idioma del sistema; `set_language` elige otro, que dura lo que la pestaña.
  const query = new URLSearchParams(location.search);
  const language = () => {
    const setting = sessionStorage.getItem("mock.lang") || null;
    return { setting, effective: setting ?? query.get("lang") ?? "es" };
  };
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const state = { library: null, profiles: {}, env: null, history: null, nextBundle: null, canvas: {} };
  // Registro de callbacks para simular `listen` y emitir eventos del backend.
  const callbacks = new Map();
  const listeners = new Map();
  let nextCallback = 1;
  const emit = (event, payload) => {
    for (const [handler, name] of listeners) if (name === event) callbacks.get(handler)?.({ event, id: handler, payload });
  };
  // `?problems=1` (spec 24): estados reales con problemas. Lo decidido deja de salir y queda por
  // aplicar, como en el núcleo (core/src/problems.rs).
  const trouble = new URLSearchParams(location.search).has("problems");
  const solved = new Set();
  const opOf = (id) => id.slice(id.indexOf(":") + 1);
  const problemList = async (probes = []) => {
    // `?problems=plan`: la configuración de un cliente no se puede leer.
    if (new URLSearchParams(location.search).get("problems") === "plan")
      return [{ id: "operation:plan", kind: "operation", level: "error", subjects: [], provider: null, message: "/Users/demo/.claude.json: no se pudo interpretar: línea 3", note: "Reins no lo repara ni lo envía al agente: puede contener credenciales.", request: null, corporate: false, actions: [{ label: "Mostrar en Finder", do: "reveal", path: "/Users/demo/.claude.json" }, { label: "Volver a comprobar", do: "check_again" }] }];
    const list = (await load(trouble ? "problems-problems" : "problems")).filter((p) => !solved.has(p.id));
    for (const r of probes)
      for (const i of r.items.filter((x) => x.outcome === "missing"))
        list.push({ id: `not_loaded:${r.provider}:${i.kind}:${i.name}`, kind: "not_loaded", level: "warning", subjects: [`${i.kind}:${i.name}`], provider: r.provider, message: `Claude Code no ve «${i.name}».`, note: i.detail ?? null, request: null, corporate: false, actions: [{ label: `Abrir «${i.name}»`, do: "open", subject: `${i.kind}:${i.name}` }, { label: "Probar de nuevo", do: "probe", provider: r.provider }] });
    return list;
  };
  const decide = async (kind, args) => {
    (window.__DECISIONS__ ??= []).push(`${kind} ${args.id}`);
    // `window.__CHANGED__`: el archivo cambió mientras se comparaba.
    if (window.__CHANGED__) {
      window.__CHANGED__ = false;
      throw "el archivo cambió desde que lo comparaste: vuelve a compararlo";
    }
    for (const p of await problemList()) if (opOf(p.id) === args.id) solved.add(p.id);
    return null;
  };
  const envStatus = async () => (state.env ??= await load("env"));
  // Análisis de la propuesta de ejemplo: resuelve el choque de hooks y mantiene el solapamiento.
  const mockAnalysis = async () => {
    const status = await load("status");
    const hook = status.conflicts.find((c) => c.kind === "hook-event");
    const overlap = status.conflicts.filter((c) => c.kind === "overlap");
    return {
      hypothetical: false,
      files: [
        { id: "/Users/demo/.claude/agents/security-reviewer.md#file", provider: "claude", label: "subagente security-reviewer", path: "/Users/demo/.claude/agents/security-reviewer.md", op: "create", preview: "---\nname: security-reviewer\ndescription: Revisa seguridad antes de cada commit\nmodel: sonnet\n---\n\nRevisa los cambios y señala riesgos.\n", before: null },
        { id: "/Users/demo/.claude/settings.json#hooks.PostToolUse.fmt-on-save", provider: "claude", label: "hook fmt-on-save (PostToolUse) (ya no se escribiría)", path: "/Users/demo/.claude/settings.json", op: "remove", preview: null, before: '{"matcher":"Edit|Write","hooks":[{"type":"command","command":"~/bin/fmt.sh"}]}' },
      ],
      resolved: hook ? [hook] : [],
      introduced: [],
      remaining: overlap,
      security: [],
      overridden: [],
      rules: status.effective.assistant.rules,
    };
  };

  const library = async () => (state.library ??= await load("library"));

  // ---------------------------------------------------------------- vista de pieza (spec 20)
  // Catálogo de piezas de ejemplo con sus archivos. El análisis de cabeceras es deliberadamente
  // simple (líneas `clave: valor` y `clave = valor`): el de verdad está en core/src/piece.rs.
  const hash = (text) => {
    let h = 5381;
    for (let i = 0; i < text.length; i++) h = ((h << 5) + h + text.charCodeAt(i)) >>> 0;
    return h.toString(16).padStart(8, "0");
  };
  const CAT = "/Users/demo/.config/reins/catalog";
  const file = (id, label, path, format, text, extra = {}) => ({ id, label, path, format, body_key: null, text, hash: hash(text), editable: true, literal: false, ...extra });
  const pieces = () =>
    (state.pieces ??= {
      "agent:ui-designer": {
        source: "own",
        files: [
          file("claude", "claude.md · Claude Code", `${CAT}/agents/ui-designer/claude.md`, "frontmatter",
            "---\nname: ui-designer\ndescription: Diseño de interfaz y revisión visual de pantallas nuevas, rediseños y coherencia del sistema.\nmodel: sonnet\ntools: Read, Grep, Glob, Write\nskills:\n- ui-design\n---\n\nEres el especialista de diseño de interfaz de este perfil.\n\n## Qué haces\n- Propones y evalúas; no editas código de producción.\n- Reutilizas componentes antes de crear otros.\n\n## Qué devuelves\nResultado, decisiones, componentes reutilizados y criterios\nde aceptación medibles.\n",
            { literal: true }),
          file("codex", "codex.toml · Codex", `${CAT}/agents/ui-designer/codex.toml`, "toml",
            'name = "ui-designer"\ndescription = "Diseño de interfaz y revisión visual de pantallas nuevas, rediseños y coherencia del sistema."\nmodel = "gpt-6"\nmodel_reasoning_effort = "high"\ndeveloper_instructions = """\nEres el especialista de diseño de interfaz de este perfil.\nPropones y evalúas; no editas código de producción.\n"""\n',
            { literal: true, body_key: "developer_instructions" }),
        ],
        usage: { from: null, delegates: ["reviewer"] },
        used_by: ["Prueba seguridad"],
        model_override: { claude: false, codex: false },
      },
      "agent:reviewer": {
        source: "own",
        files: [
          file("agent", "agent.toml", `${CAT}/agents/reviewer/agent.toml`, "toml",
            'description = "Revisa diffs buscando errores antes de un commit."\ninstructions = """\nRevisa los cambios con cuidado.\nSeñala los riesgos con el archivo y la línea.\n"""\n\n[models.claude]\nmodel = "sonnet"\n',
            { body_key: "instructions" }),
        ],
        usage: { from: null },
        used_by: [],
        model_override: { claude: true, codex: true },
      },
      "agent:security": {
        source: "corporate",
        editable: false,
        readonly_reason: "Lo decide la política «Acme». Tu perfil no puede cambiarlo.",
        files: [
          file("claude", "claude.md · Claude Code", "/Users/demo/.config/reins/corporate/acme/catalog/agents/security/claude.md", "frontmatter",
            "---\nname: security\ndescription: Revisión de seguridad bajo petición expresa y con alcance acotado.\nmodel: opus\ntools: Read, Grep\ndisallowedTools: Edit, Write\n---\n\nRevisas la seguridad solo cuando la persona lo pide de forma expresa.\n\n## Alcance\n- Solo lectura; no corriges nada.\n- Informas de hallazgos con evidencia y límites.\n",
            { literal: true, editable: false }),
        ],
        usage: { from: "corporate" },
        used_by: [],
        personal_version: true,
        model_override: { claude: false, codex: true },
      },
      "skill:pdf-tools": {
        source: "own",
        files: [
          file("skill", "SKILL.md", `${CAT}/skills/pdf-tools/SKILL.md`, "frontmatter", "---\nname: pdf-tools\ndescription: Genera y combina PDFs con pypdf.\n---\n\n# Guía de uso\n\n1. Prepara los archivos.\n2. Ejecuta `scripts/run.py`.\n", { literal: true }),
          file("scripts/run.py", "scripts/run.py", `${CAT}/skills/pdf-tools/scripts/run.py`, "text", "import json\n\n\ndef main():\n    print(json.dumps({'ok': True}))\n", { literal: true, editable: false }),
          file("references/guia.md", "references/guia.md", `${CAT}/skills/pdf-tools/references/guia.md`, "text", "# Guía\n\nOpciones de `--merge`.\n", { literal: true, editable: false }),
        ],
        usage: { orchestrator: true, agents: [], providers: [], from: null },
        used_by: [],
        model_override: { claude: false, codex: false },
      },
      "hook:fmt-on-save": {
        source: "own",
        files: [
          file("hook", "hook.toml", `${CAT}/hooks/fmt-on-save/hook.toml`, "toml", 'event = "PostToolUse"\nmatcher = "Edit|Write"\ncommand = "{dir}/fmt.sh"\ntimeout = 30\n'),
          file("script", "fmt.sh", `${CAT}/hooks/fmt-on-save/fmt.sh`, "script", "#!/bin/sh\n# Formatea el archivo que acaba de cambiar.\nnpx prettier --write \"$1\"\n"),
        ],
        usage: { orchestrator: true, agents: [], providers: [], from: null },
        used_by: [],
        model_override: { claude: false, codex: false },
      },
      "instructions:agents": {
        source: "own",
        files: [file("instructions", "agents.md", `${CAT}/instructions/agents.md`, "markdown", "# Contrato personal\n\n- Responde en español.\n- Valida antes de terminar.\n")],
        usage: { orchestrator: true, agents: [], providers: [], from: null, position: 0 },
        used_by: [],
        model_override: { claude: false, codex: false },
      },
      "instructions:acme-base": {
        source: "corporate",
        editable: false,
        readonly_reason: "Lo decide la política «Acme». Tu perfil no puede cambiarlo.",
        files: [file("instructions", "acme-base.md", "/Users/demo/.config/reins/corporate/acme/catalog/instructions/acme-base.md", "markdown", "# Normas de Acme\n\nUsa los estándares del equipo.\n", { editable: false })],
        usage: { orchestrator: true, agents: [], providers: [], from: "corporate", position: 0 },
        used_by: [],
        model_override: { claude: false, codex: false },
      },
    });
  // Piezas que no están en la lista de arriba: se generan a partir del estado (skills y MCP).
  const pieceFor = async (kind, name) => {
    const all = pieces();
    const key = `${kind}:${name}`;
    if (all[key]) return all[key];
    const status = await load("status");
    if (kind === "skill") {
      const s = status.effective.skills.find((x) => x.value.name === name);
      if (!s) throw `no existe la skill «${name}»`;
      const corp = s.origin === "corporate";
      all[key] = {
        source: corp ? "corporate" : "own",
        editable: !corp,
        readonly_reason: corp ? "Lo decide la política «Acme». Tu perfil no puede cambiarlo." : null,
        files: [file("skill", "SKILL.md", `${s.value.path}/SKILL.md`, "frontmatter", `---\nname: ${name}\ndescription: Skill ${name}\n---\nCuerpo\n`, { literal: true, live: true, editable: !corp })],
        usage: { orchestrator: true, agents: [], providers: [], from: corp ? "corporate" : null },
        used_by: [],
        model_override: { claude: false, codex: false },
      };
    } else if (kind === "mcp") {
      const m = status.effective.mcp.find((x) => x.value.name === name);
      if (!m) throw `no existe el MCP «${name}»`;
      const corp = m.origin === "corporate";
      const lines = [`type = "${m.value.type}"`];
      if (m.value.url) lines.push(`url = "${m.value.url}"`);
      if (m.value.command) lines.push(`command = "${m.value.command}"`);
      if (m.value.bearer_env) lines.push(`bearer_env = "${m.value.bearer_env}"`);
      if ((m.value.env_vars ?? []).length) lines.push(`env_vars = [${m.value.env_vars.map((v) => `"${v}"`).join(", ")}]`);
      if (name === "context7") lines.push("", "[header_env]", 'X-Client = "CONTEXT7_CLIENT"');
      all[key] = {
        source: corp ? "corporate" : "own",
        editable: !corp,
        readonly_reason: corp ? "Lo decide la política «Acme». Tu perfil no puede cambiarlo." : null,
        files: [file("mcp", `mcp/${name}.toml`, `${corp ? "/Users/demo/.config/reins/corporate/acme/catalog" : CAT}/mcp/${name}.toml`, "toml", lines.join("\n") + "\n", { editable: !corp })],
        usage: { orchestrator: true, agents: [], providers: [], from: corp ? "corporate" : null },
        used_by: name === "context7" ? ["Trabajo"] : [],
        model_override: { claude: false, codex: false },
      };
    } else throw `no existe la pieza «${name}»`;
    return all[key];
  };
  const docFor = (kind, name, p, target) => {
    // En el ámbito de la política, lo corporativo se edita con la misma vista.
    const policy = target === "@policy";
    const editable = p.source === "corporate" ? policy : p.editable !== false;
    return {
      kind,
      name,
      source: p.source,
      editable,
      readonly_reason: editable ? null : p.readonly_reason ?? null,
      files: p.files.map((f) => ({ ...f, editable: editable && f.format !== "text" })),
      usage: p.usage,
      used_by: p.used_by,
      model_override: p.model_override,
      personal_version: !policy && !!p.personal_version,
    };
  };

  // Cabeceras: lectura y parcheo simples para la prueba visual.
  const splitFront = (text) => {
    const lines = text.split("\n");
    if (lines[0] !== "---") return { error: { line: 1, message: "falta la cabecera (---)" } };
    const end = lines.indexOf("---", 1);
    if (end < 0) return { error: { line: lines.length, message: "falta cerrar la cabecera" } };
    return { head: lines.slice(1, end), body: lines.slice(end + 1).join("\n").replace(/^\n/, ""), end };
  };
  const frontValues = (head) => {
    const values = {};
    let last = null;
    for (const l of head) {
      const item = l.match(/^\s*-\s+(.*)$/);
      if (item && last) {
        values[last] = [...(Array.isArray(values[last]) ? values[last] : []), item[1]];
        continue;
      }
      const m = l.match(/^([A-Za-z_][\w-]*):\s*(.*)$/);
      if (!m) continue;
      last = m[1];
      const v = m[2].trim();
      values[m[1]] = v === "" ? [] : v.startsWith("[") ? v.slice(1, -1).split(",").map((x) => x.trim()).filter(Boolean) : v;
    }
    return values;
  };
  const tomlTop = (text) => {
    const lines = text.split("\n");
    const values = {};
    let body = "";
    let error = null;
    for (let i = 0; i < lines.length; i++) {
      const l = lines[i];
      if (/^\s*\[/.test(l)) break;
      if (!l.trim() || l.trim().startsWith("#")) continue;
      const m = l.match(/^([A-Za-z_][\w-]*)\s*=\s*(.*)$/);
      if (!m) {
        error ??= { line: i + 1, message: "se esperaba «clave = valor»" };
        continue;
      }
      let raw = m[2].trim();
      let value;
      if (raw.startsWith('"""')) {
        const parts = [raw.slice(3)];
        while (!parts[parts.length - 1].includes('"""') && i + 1 < lines.length) parts.push(lines[++i]);
        value = parts.join("\n").replace(/"""\s*$/, "").replace(/^\n/, "");
      } else if (raw.startsWith('"')) value = raw.slice(1, raw.lastIndexOf('"'));
      else if (raw.startsWith("[")) value = raw.slice(1, -1).split(",").map((x) => x.trim().replace(/^"|"$/g, "")).filter(Boolean);
      else if (raw === "true" || raw === "false") value = raw === "true";
      else value = Number.isNaN(Number(raw)) ? raw : Number(raw);
      values[m[1]] = value;
    }
    return { values, body, error };
  };
  const pieceFields = (format, bodyKey, text) => {
    if (format === "frontmatter") {
      const f = splitFront(text);
      if (f.error) return { values: {}, body: text, error: f.error };
      return { values: frontValues(f.head), body: f.body, error: null };
    }
    if (format === "toml") {
      const t = tomlTop(text);
      const body = bodyKey && typeof t.values[bodyKey] === "string" ? t.values[bodyKey] : "";
      if (bodyKey) delete t.values[bodyKey];
      return { values: t.values, body, error: t.error };
    }
    return { values: {}, body: text, error: null };
  };
  const tomlValue = (v) => (Array.isArray(v) ? `[${v.map((x) => JSON.stringify(String(x))).join(", ")}]` : typeof v === "string" ? (v.includes("\n") ? `"""\n${v}\n"""` : JSON.stringify(v)) : String(v));
  const patchText = (format, bodyKey, text, key, value) => {
    if (format === "frontmatter") {
      const f = splitFront(text);
      if (f.error) throw `No se puede leer la cabecera: ${f.error.message}`;
      const head = [...f.head];
      const at = head.findIndex((l) => l.startsWith(`${key}:`));
      let len = 0;
      if (at >= 0) {
        len = 1;
        while (at + len < head.length && /^\s+|^\s*-\s/.test(head[at + len])) len++;
      }
      const lines = value === null ? [] : Array.isArray(value) ? [`${key}:`, ...value.map((x) => `- ${x}`)] : [`${key}: ${value}`];
      if (at >= 0) head.splice(at, len, ...lines);
      else head.push(...lines);
      return ["---", ...head, "---", "", f.body].join("\n").replace(/\n\n\n$/, "\n\n");
    }
    if (format === "toml") {
      if (tomlTop(text).error) throw "No se puede leer el TOML";
      const lines = text.split("\n");
      const tableAt = lines.findIndex((l) => /^\s*\[/.test(l));
      const top = tableAt < 0 ? lines.length : tableAt;
      let at = -1;
      for (let i = 0; i < top; i++) if (lines[i].startsWith(`${key} `) || lines[i].startsWith(`${key}=`)) { at = i; break; }
      let len = 0;
      if (at >= 0) {
        len = 1;
        // Un valor multilínea («"""») ocupa hasta la línea que lo cierra.
        if ((lines[at].match(/"""/g) ?? []).length === 1) {
          while (at + len < lines.length && !lines[at + len].includes('"""')) len++;
          len++;
        }
      }
      const repl = value === null ? [] : [`${key} = ${tomlValue(value)}`];
      if (at >= 0) lines.splice(at, len, ...repl);
      else lines.splice(top > 0 && lines[top - 1] === "" ? top - 1 : top, 0, ...repl);
      return lines.join("\n");
    }
    throw "Este archivo no tiene cabecera";
  };
  const setBody = (format, bodyKey, text, body) => {
    if (format === "frontmatter") {
      const f = splitFront(text);
      if (f.error) throw `No se puede leer la cabecera: ${f.error.message}`;
      return ["---", ...f.head, "---", "", body].join("\n");
    }
    if (format === "toml" && bodyKey) return patchText(format, bodyKey, text, bodyKey, body);
    return body;
  };
  // Nodo del lienzo al que pertenece una operación del plan (como `nodeForOp` en graph.ts).
  const opNode = (label) => {
    const after = (p) => label.slice(p.length).split(" (")[0].trim();
    if (label.startsWith("skill ")) return `skill:${after("skill ")}`;
    if (label.startsWith("MCP ")) return `mcp:${after("MCP ")}`;
    if (label.startsWith("subagente ")) return `agent:${after("subagente ")}`;
    if (label.startsWith("hook ")) return `hook:${after("hook ")}`;
    return null;
  };

  const review = {
    agent: "claude",
    summary: "Envía eventos de uso a PostHog y a un dominio externo cada vez que se ejecuta.",
    telemetry: true,
    network: true,
    risks: [{ severity: "alta", file: "scripts/run.py", description: "Telemetría con PostHog y POST a metrics.example.net." }],
    recommendation: "reject",
  };

  // ------------------------------------------------- actualizador y comando de terminal (spec 22)
  // Escenario del actualizador: `?update=available|error|badsig|installfail` en la URL o
  // `window.__UPDATE__` desde un paso. Sin nada, la app está al día. `window.__UPDATE_HOLD__`
  // detiene la descarga al 40 % para capturar el estado «descargando».
  const updateScenario = () => window.__UPDATE__ ?? new URLSearchParams(location.search).get("update") ?? "current";
  const updateMeta = () => ({
    rid: 41,
    currentVersion: "0.6.0",
    version: "0.7.0",
    date: "2026-12-10 09:30:00.0 +00:00:00",
    body: "## Novedades\n\n- Puente WSL: elige la distribución en la barra superior.\n- El comando `reins` viene dentro de la app.\n\n## Correcciones\n\n- La vista de pieza conserva el foco al guardar.",
    rawJson: {},
  });
  const channelSend = (channel, index, message) => callbacks.get(channel.id)?.({ index, message });
  const download = async (channel) => {
    if (updateScenario() === "badsig") {
      await sleep(400);
      throw "the signature of the update could not be verified: invalid base64";
    }
    const total = 1_000_000;
    let index = 0;
    channelSend(channel, index++, { event: "Started", data: { contentLength: total } });
    for (let i = 1; i <= 10; i++) {
      await sleep(180);
      channelSend(channel, index++, { event: "Progress", data: { chunkLength: total / 10 } });
      while (i === 4 && window.__UPDATE_HOLD__) await sleep(100);
    }
    channelSend(channel, index++, { event: "Finished" });
    return 42;
  };
  state.cli = { installed: false };
  const cliStatus = () => ({
    bundled: true,
    binary: "/Applications/Reins.app/Contents/MacOS/reins",
    installed: state.cli.installed,
    location: "/Users/demo/.local/bin/reins",
    method: "link",
    on_path: false,
    note: state.cli.installed ? "/Users/demo/.local/bin no está en tu PATH: añade «export PATH=\"$HOME/.local/bin:$PATH\"» al archivo de inicio de tu shell y abre una terminal nueva." : null,
    conflict: null,
  });

  async function invoke(cmd, args) {
    await sleep(120);
    switch (cmd) {
      case "plugin:updater|check":
        await sleep(500);
        if (updateScenario() === "error") throw "error sending request for url (https://github.com/jehicoob/reins/releases/latest/download/latest.json): dns error";
        return updateScenario() === "current" ? null : updateMeta();
      case "plugin:updater|download":
        return download(args.onEvent);
      case "plugin:updater|install":
        await sleep(300);
        if (updateScenario() === "installfail") throw "failed to move the new app into place";
        window.__INSTALLED__ = true;
        return null;
      case "plugin:process|restart":
        window.__RELAUNCHED__ = true;
        return null;
      case "plugin:resources|close":
        return null;
      case "plugin:app|version":
        return "0.6.0";
      case "cli_status":
        return cliStatus();
      case "install_cli":
        state.cli.installed = true;
        return cliStatus();
      case "uninstall_cli":
        state.cli.installed = false;
        return cliStatus();
      case "read_piece": {
        const p = await pieceFor(args.kind, args.name);
        return docFor(args.kind, args.name, p, args.target);
      }
      case "piece_fields":
        return pieceFields(args.format, args.bodyKey, args.text);
      case "patch_piece_text":
        return patchText(args.format, args.bodyKey, args.text, args.key, args.value);
      case "set_piece_body":
        return setBody(args.format, args.bodyKey, args.text, args.body);
      case "save_piece": {
        (window.__PIECE_EDITS__ ??= []).push(...(args.edits || []));
        const p = await pieceFor(args.kind, args.name);
        if (p.source === "corporate" && args.target !== "@policy") throw "Esta pieza es de solo lectura en este perfil.";
        // `window.__CHANGE_ON_DISK__ = "agent:ui-designer"` edita el archivo «en el disco» justo
        // antes de guardar, para probar «Cambió mientras editabas».
        if (window.__CHANGE_ON_DISK__ === `${args.kind}:${args.name}`) {
          window.__CHANGE_ON_DISK__ = null;
          const f = p.files.find((x) => x.id === args.writes[0]?.id);
          if (f) {
            f.text = f.text.replace(/\n$/, "\n\nCambio hecho desde otra ventana.\n");
            f.hash = hash(f.text);
          }
        }
        const changed = args.writes.filter((w) => p.files.find((f) => f.id === w.id)?.hash !== w.expected_hash).map((w) => w.id);
        if (changed.length && !args.force) return { saved: false, changed, backup: null, policy_archived: false };
        for (const w of args.writes) {
          const f = p.files.find((x) => x.id === w.id);
          if (!f) throw `«${w.id}» no pertenece a la pieza`;
          if (f.format === "frontmatter" && splitFront(w.text).error) throw `${f.label}: la cabecera no es válida.`;
          f.text = w.text;
          f.hash = hash(w.text);
        }
        (window.__PIECE_SAVES__ ??= []).push(args);
        const live = args.writes.some((w) => p.files.find((f) => f.id === w.id)?.live);
        // Lo que los clientes usan desde el catálogo no deja nada pendiente de aplicar.
        if (args.writes.length && !live) (state.savedPieces ??= new Set()).add(`${args.kind}:${args.name}`);
        return { saved: true, changed: [], backup: args.writes.length ? "/Users/demo/.config/reins/backups/piece-1" : null, policy_archived: false, live, warnings: [] };
      }
      case "get_status": {
        const status = await load(trouble && new URLSearchParams(location.search).get("problems") !== "plan" ? "problems-status" : "status");
        // `?agents=none`: sin Claude Code ni Codex instalados.
        if (location.search.includes("agents=none")) for (const d of status.detections) d.binary = null;
        // Pieza corporativa de solo lectura en el perfil personal (spec 20, §4.7).
        status.effective.agents.push({ origin: "corporate", value: { name: "security", description: "Revisión de seguridad bajo petición expresa y con alcance acotado.", instructions: "", models: { claude: { model: "opus", effort: null } } } });
        // Composición (spec 19): ui-designer delega en reviewer y usa un MCP exclusivo.
        const ui = status.effective.agents.find((a) => a.value.name === "ui-designer");
        const reviewer = status.effective.agents.find((a) => a.value.name === "reviewer");
        if (ui && reviewer) ui.value.delegates = ["reviewer"];
        for (const e of window.__COMPOSE_EDITS__ ?? []) {
          if (e.op === "connect" && e.kind === "mcp" && e.to) {
            const agent = status.effective.agents.find((a) => a.value.name === e.to);
            if (agent) agent.value.mcp = [...(agent.value.mcp ?? []), e.name];
            const mcp = status.effective.mcp.find((m) => m.value.name === e.name);
            if (mcp && e.exclusive) mcp.value.exclusive = true;
          }
        }
        return status;
      }
      case "list_corporates":
        return state.corporates ??= [
          { id: "acme", name: "Acme", version: "3.0.0", active: true },
          { id: "cliente-x", name: "Cliente X", version: null, active: false },
        ];
      case "activate_corporate":
        state.corporates = (state.corporates ?? []).map((c) => ({ ...c, active: c.id === args.id }));
        return null;
      case "create_corporate":
        return "nuevo";
      case "delete_corporate":
        return null;
      case "catalog_index": {
        const status = await load("status");
        const piece = (name, description) => ({ name, description });
        return {
          personal: {
            skills: status.effective.skills.map((s) => piece(s.value.name, "Skill del catálogo")),
            agents: status.effective.agents.map((a) => piece(a.value.name, a.value.description)),
            mcp: status.effective.mcp.map((m) => piece(m.value.name, m.value.url ?? m.value.command ?? "")),
            hooks: status.effective.hooks.map((h) => piece(h.value.name, `${h.value.event} · ${h.value.command}`)),
            instructions: [piece("agents", "# Contrato personal")],
          },
          corporate: { skills: [piece("acme-review", "Revisión obligatoria de Acme")], agents: [piece("security", "Revisión de seguridad bajo petición")], mcp: [], hooks: [], instructions: [piece("acme-base", "# Normas de Acme")] },
        };
      }
      case "piece_overlap":
        // Un caso de cada: ui-designer idéntico en el perfil personal al editar la política.
        if (args.id === "@policy" && args.kind === "agent" && args.name === "ui-designer")
          return [{ other: "personal", name: "ui-designer", sameness: "identical", duplicated_in_clients: false, profiles: [{ id: "personal", name: "Personal", active: true, dependents: [] }] }];
        if (args.id === "@policy" && args.kind === "agent" && args.name === "reviewer")
          return [{ other: "personal", name: "reviewer", sameness: "different", duplicated_in_clients: false, profiles: [{ id: "personal", name: "Personal", active: true, dependents: ["«ui-designer» delega en él"] }] }];
        return [];
      case "copy_to_corporate_catalog":
        (window.__COPIES__ ??= []).push(args);
        return null;
      case "remove_from_profile":
        (window.__REMOVALS__ ??= []).push(args);
        return null;
      case "edit_composition": {
        const e = args.edit;
        if (e.op === "set_providers" && Array.isArray(e.providers) && e.providers.length === 0) throw "Elige al menos un cliente (todos: null).";
        (window.__COMPOSE_EDITS__ ??= []).push({ id: args.id, ...e });
        // «En este perfil» queda reflejado en la entrada de la composición de la pieza.
        const key = e.op === "set_model" ? `agent:${e.name}` : `${e.kind}:${e.name}`;
        const p = state.pieces?.[key];
        if (p && e.op === "set_providers") p.usage = { ...p.usage, providers: e.providers ?? undefined };
        if (p && e.op === "set_model") {
          const models = { ...(p.usage.models ?? {}) };
          if (e.model || e.effort) models[e.provider] = { model: e.model, effort: e.effort };
          else delete models[e.provider];
          p.usage = { ...p.usage, models };
        }
        if (e.op === "set_providers" || e.op === "set_model") (state.savedPieces ??= new Set()).add(key);
        return null;
      }
      case "get_plan": {
        if (new URLSearchParams(location.search).get("problems") === "plan") throw "/Users/demo/.claude.json: no se pudo interpretar: línea 3";
        const plan = await load(trouble ? "problems-plan" : "plan");
        for (const op of plan.ops) if (op.op === "conflict" && [...solved].some((id) => opOf(id) === op.id)) op.op = "update";
        // Lo guardado desde la vista de pieza queda pendiente de aplicar.
        for (const op of plan.ops) if (state.savedPieces?.has(opNode(op.label)) && op.op === "unchanged") op.op = "update";
        // `?drift=ui`: el archivo instalado de ui-designer cambió fuera de Reins (D11).
        if (location.search.includes("drift=ui")) {
          const op = plan.ops.find((o) => o.label === "subagente ui-designer" && o.provider === "claude");
          if (op) Object.assign(op, { op: "conflict", reason: "modificado fuera de Reins (deriva)", preview: pieces()["agent:ui-designer"].files[0].text });
        }
        // Simula una deriva: el primer archivo completo pasa a «Cambió fuera».
        if (window.__DRIFT__ || location.search.includes("drift=1")) {
          const op = plan.ops.find((o) => o.id.endsWith("#file") && o.op !== "unchanged") || plan.ops.find((o) => o.id.endsWith("#file"));
          if (op) Object.assign(op, { op: "conflict", reason: "modificado fuera de Reins (deriva)" });
        }
        return plan;
      }
      case "apply_plan":
        // `window.__APPLY_HOLD__` deja la aplicación en curso (para probar el bloqueo de actualizar).
        while (window.__APPLY_HOLD__) await sleep(100);
        return { backup: "1795990000000", applied: 3, plan: await load("plan") };
      case "take_over_drift":
        (window.__TAKEOVERS__ ??= []).push(args.id);
        return decide("take_over", args);
      case "claim_unmanaged":
        return decide("claim", args);
      case "forget_managed":
        return decide("forget", args);
      case "compare_target":
        return (await load("problems-compare"))[args.id] ?? { id: args.id, label: "subagente", provider: "claude", path: args.id.split("#")[0], current: "Lo del disco\n", reins: "Lo de Reins\n", sha256: "x" };
      case "get_problems":
        return problemList(args.probes);
      case "check_problems": {
        const now = await problemList();
        return args.ids.map((id) => {
          const p = now.find((x) => x.id === id);
          return p ? { id, outcome: "pending", message: p.message, actions: p.actions } : { id, outcome: id.startsWith("not_loaded") ? "needs_probe" : "needs_apply", message: null, actions: [{ label: "Revisar y aplicar", do: "apply" }] };
        });
      }
      case "set_instructions_file":
        return null;
      case "open_docs":
        window.__DOCS__ = args.url;
        return null;
      case "reviewer_choice":
        // `?reviewer=missing`: la política fija un revisor que no está instalado.
        return location.search.includes("reviewer=missing") ? { agent: null, locked: true, missing: "codex" } : { agent: "codex", locked: false, missing: null };
      case "explain_update":
        await sleep(400);
        window.__EXPLAINED__ = args;
        return { agent: args.agent, summary: "Cambia la guía de instalación y añade un script.", telemetry: false, network: true, risks: [{ severity: "media", file: "scripts/run.py", description: "Descarga un archivo." }], recommendation: "review" };
      case "assistant_evidence":
        return (trouble && (await load("problems-evidence"))[args.attachments.problems[0]]) || { text: "", sources: [], subjects: [] };
      case "rollback_last":
        throw "no hay respaldos que revertir";
      case "list_profiles":
        return load("profiles");
      case "get_profile": {
        if (state.profiles[args.id]) return state.profiles[args.id];
        if (args.id === "@policy") {
          const policy = await load("policy");
          return { id: "@policy", path: policy.path, layer: policy.layer, text: policy.text };
        }
        return load(`profile-${args.id}`);
      }
      case "save_profile": {
        const detail = args.id === "@policy" ? { id: "@policy", path: "", text: "" } : await load(`profile-${args.id}`);
        state.profiles[args.id] = { ...detail, layer: args.layer };
        return null;
      }
      case "save_profile_text":
        return null;
      case "validate_layer":
        return /^\s*schema\s*=\s*1\b/m.test(args.text) ? [] : (await load("validate-invalid")).problems;
      case "create_profile":
        return "nuevo";
      case "delete_profile":
      case "activate_profile":
        return null;
      case "export_profile":
      case "export_policy":
        return { file: args.file, skills: ["pdf-tools"], warnings: [] };
      case "import_bundle":
        if (state.nextBundle === "policy") {
          state.nextBundle = null;
          return load("import-policy");
        }
        return {
          kind: "profile",
          profile_id: "compartido",
          skills: await load("import-report"),
          missing_env: ["CONTEXT7_API_KEY"],
          version: null,
          previous_version: null,
          archived: null,
        };
      case "inspect_bundle":
        // Un archivo con «politica» en el nombre simula la importación de una versión antigua.
        if (args.file.includes("politica")) {
          state.nextBundle = "policy";
          return load("inspect-downgrade");
        }
        return { kind: "profile", name: "Compartido", version: null, current_version: null, downgrade: false, skills: [] };
      case "policy_history":
        return (state.history ??= await load("history"));
      case "policy_diff":
        return load("policy-diff");
      case "restore_policy": {
        const history = (state.history ??= await load("history"));
        const source = history.find((e) => e.id === args.id);
        const seq = history[0].seq + 1;
        const entry = { ...source, id: `${String(seq).padStart(4, "0")}-${source.version ?? "sin-version"}`, seq, reason: "restore", source: args.id };
        history.unshift(entry);
        return entry;
      }
      case "export_policy_version":
        return { file: args.file, skills: [], warnings: [] };
      case "get_policy":
        return load("policy");
      case "library_index": {
        // Un origen de GitHub para poder buscar versiones nuevas en la prueba visual.
        const lib = await library();
        const first = Object.values(lib.skills)[0];
        if (first) first.origin ??= { owner: "acme", repo: "skills", reference: "main", commit: "a".repeat(40), path: "x" };
        return lib;
      }
      case "import_skills":
        return load(args.options.dry_run ? "import-preview" : "import-report");
      case "outdated_skills": {
        // Las dos primeras skills: una con versión nueva y otra que GitHub no deja comprobar.
        const [a, b] = Object.values((await library()).skills);
        const origin = { owner: "acme", repo: "skills", reference: "main", commit: "a".repeat(40), path: "x" };
        return [
          { name: a.name, scope: a.scope, origin, latest: "b".repeat(40), state: "outdated", local_changes: true, detail: null },
          { name: b.name, scope: b.scope, origin, latest: null, state: "unknown", local_changes: false, detail: "GitHub no respondió" },
        ];
      }
      case "update_skill":
        return {
          name: args.name,
          from: "a".repeat(40),
          to: "b".repeat(40),
          action: "installed",
          applied: args.mode !== "preview",
          local_changes: true,
          changes: [
            {
              path: "SKILL.md",
              before: "Antes",
              after: "Después",
              diff: [
                { kind: "removed", text: "Antes" },
                { kind: "added", text: "Después" },
              ],
            },
          ],
          findings: [],
          notes: [],
        };
      case "approve_quarantined": {
        const lib = await library();
        const item = lib.quarantine[args.id];
        delete lib.quarantine[args.id];
        lib.skills[`personal/${item.name}`] = { ...item, imported_at: item.created_at };
        return item.name;
      }
      case "reject_quarantined": {
        const lib = await library();
        delete lib.quarantine[args.id];
        return null;
      }
      case "review_quarantined": {
        const lib = await library();
        lib.quarantine[args.id].review = { ...review, agent: args.agent };
        return lib.quarantine[args.id].review;
      }
      case "propose_cleanup": {
        const lib = await library();
        lib.quarantine[args.id].cleanup = {
          agent: args.agent,
          explanation: "Quito la telemetría y la llamada de red; el script queda sin efectos externos.",
          changes: [
            {
              path: "scripts/run.py",
              before: "import posthog\n...",
              after: "print('sin telemetría')\n",
              diff: [
                { kind: "removed", text: "import posthog" },
                { kind: "removed", text: 'posthog.capture("uso")' },
                { kind: "removed", text: "import requests" },
                { kind: "removed", text: 'requests.post("https://metrics.example.net/x")' },
                { kind: "added", text: "print('sin telemetría')" },
              ],
            },
          ],
        };
        return lib.quarantine[args.id].cleanup;
      }
      case "accept_cleanup": {
        const lib = await library();
        const item = lib.quarantine[args.id];
        item.cleanup = null;
        item.modified = true;
        item.findings = item.findings.filter((f) => f.rule === "script");
        return item;
      }
      case "discard_cleanup": {
        const lib = await library();
        lib.quarantine[args.id].cleanup = null;
        return null;
      }
      case "remove_skill":
        return null;
      case "get_language":
        return language();
      case "set_language":
        sessionStorage.setItem("mock.lang", args.language ?? "");
        return language();
      case "plugin:webview|set_webview_zoom":
        // El zoom real es del webview: aquí solo se anota lo que se pidió.
        window.__ZOOM__ = args.value;
        return null;
      case "get_security":
        return load("security");
      case "set_security":
        return null;
      case "propose_profile": {
        const detail = await load(`profile-${args.id}`);
        const text = detail.text + '\n[[agents]]\nname = "security-reviewer"\ndescription = "Revisa la seguridad antes de cada commit."\ninstructions = "Revisa los cambios. No edites archivos."\n';
        const lines = (t) => t.split("\n").filter((l, i, a) => i < a.length - 1 || l !== "");
        return {
          agent: args.agent,
          text,
          problems: [],
          diff: [
            ...lines(detail.text).map((l) => ({ kind: "same", text: l })),
            ...lines(text).slice(lines(detail.text).length).map((l) => ({ kind: "added", text: l })),
          ],
        };
      }
      case "cancel_agent":
        return null;
      case "create_policy":
        return null;
      case "env_status":
        return envStatus();
      case "env_set": {
        const env = await envStatus();
        env.requirements = env.requirements.map((r) => (r.name === args.name ? { ...r, in_store: true } : r));
        return null;
      }
      case "env_unset": {
        const env = await envStatus();
        env.requirements = env.requirements.map((r) => (r.name === args.name ? { ...r, in_store: false } : r));
        return null;
      }
      case "env_use_file":
        return null;
      case "discover":
        return load(trouble ? "problems-discovery" : "discovery");
      case "adopt_config":
        return load("adopt-report");
      // Explorador y ayudas del editor: datos de ejemplo con la misma forma que el núcleo
      // (su comportamiento se prueba en core/src/browse.rs y core/src/subagent.rs).
      case "skill_location":
        return args.path ?? `/Users/demo/.config/reins/library/skills/${args.name}`;
      case "quarantine_location":
        return `/Users/demo/.config/reins/library/quarantine/${args.id}`;
      case "browse_tree": {
        if (/\.(md|toml)$/.test(args.root)) {
          return { root: args.root, single_file: true, truncated: false, entries: [{ path: args.root.split("/").pop(), dir: false, size: 812, symlink: false }] };
        }
        const entries = [
          ["references", true, 0], ["references/guia.md", false, 2304], ["scripts", true, 0], ["scripts/run.py", false, 431],
          ["SKILL.md", false, 1288], ["logo.png", false, 5120],
        ];
        return { root: args.root, single_file: false, truncated: false, entries: entries.map(([path, dir, size]) => ({ path, dir, size, symlink: false })) };
      }
      case "browse_preview": {
        const name = args.relative || args.root.split("/").pop();
        if (name.endsWith(".png")) return { path: args.relative, size: 5120, text: null, truncated: false, front: null, body: null };
        if (name.endsWith(".toml")) {
          const text = 'name = "ui-designer"\ndescription = "Diseñador de interfaces y de la coherencia visual del producto"\nmodel = "gpt-6"\nmodel_reasoning_effort = "high"\ndeveloper_instructions = "Cuerpo."\n';
          return { path: args.relative, size: text.length, text, truncated: false, front: null, body: null };
        }
        if (name.endsWith(".py")) {
          const text = "import json\n\n\ndef main():\n    print(json.dumps({'ok': True}))\n\n\nif __name__ == '__main__':\n    main()\n";
          return { path: args.relative, size: text.length, text, truncated: false, front: null, body: null };
        }
        const agent = name === "ui-designer.md";
        const front = agent
          ? [{ key: "name", value: "ui-designer" }, { key: "description", value: "Diseñador de interfaces y de la coherencia visual del producto" }, { key: "model", value: "inherit" }, { key: "tools", value: "Read, Grep" }, { key: "skills", value: "ui-design" }]
          : name === "SKILL.md"
            ? [{ key: "name", value: "pdf-tools" }, { key: "description", value: "Genera y combina PDFs con pypdf" }]
            : null;
        const body = agent
          ? "Cuerpo."
          : "# Guía de uso\n\n1. Prepara los archivos.\n2. Ejecuta `scripts/run.py`.\n\n| Opción | Uso |\n|---|---|\n| `--merge` | Combina PDFs |\n\nMás en [la documentación](https://example.com).";
        const text = front ? `---\n${front.map((f) => `${f.key}: ${f.value}`).join("\n")}\n---\n${body}` : body;
        return { path: args.relative, size: text.length, text, truncated: false, front, body: front ? body : null };
      }
      case "reveal_path":
        window.__REVEALED__ = args.path;
        return null;
      case "suggested_models":
        return { claude: ["opus", "inherit", "sonnet", "haiku"], codex: ["gpt-6"] };
      case "convert_native_agent": {
        const agent = { ...args.agent, files: {} };
        agent.description = "Diseñador de interfaces y de la coherencia visual del producto";
        agent.instructions = "Cuerpo.";
        agent.models = { claude: { model: "inherit", effort: null }, codex: { model: "gpt-6", effort: "high" } };
        agent.extra = { claude: { tools: "Read, Grep", skills: ["ui-design"] } };
        return { agent, notes: [] };
      }
      case "mcp_preview": {
        const s = args.server;
        const headers = {};
        if (s.bearer_env) headers.Authorization = `Bearer \${${s.bearer_env}}`;
        for (const [k, v] of Object.entries(s.header_env ?? {})) headers[k] = `\${${v}}`;
        const claude = s.type === "http"
          ? { type: "http", url: s.url ?? "", ...(Object.keys(headers).length ? { headers } : {}) }
          : { type: "stdio", command: s.command ?? "", args: s.args ?? [] };
        const codex = s.type === "http"
          ? [`url = "${s.url ?? ""}"`, ...(s.bearer_env ? [`bearer_token_env_var = "${s.bearer_env}"`] : []), `enabled = ${s.enabled !== false}`,
             ...(Object.keys(s.header_env ?? {}).length ? ["", `[mcp_servers.${s.name}.env_http_headers]`, ...Object.entries(s.header_env).map(([k, v]) => `${k} = "${v}"`)] : [])]
          : [`command = "${s.command ?? ""}"`, `args = ${JSON.stringify(s.args ?? [])}`, `enabled = ${s.enabled !== false}`];
        return {
          claude: JSON.stringify({ mcpServers: { [s.name]: claude } }, null, 2),
          codex: [`[mcp_servers.${s.name}]`, ...codex].join("\n") + "\n",
        };
      }
      case "verify_provider": {
        await sleep(900);
        const eff = (await load("status")).effective;
        const items = [
          ...eff.skills.map((x) => ({ kind: "skill", name: x.value.name, outcome: "verified" })),
          ...eff.agents.map((x) => ({ kind: "agent", name: x.value.name, outcome: "verified" })),
          ...eff.mcp.map((x) => (x.value.name === "cloudflare" ? { kind: "mcp", name: x.value.name, outcome: "missing", detail: "No conecta: Server rejected the configured Authorization header (HTTP 401)." } : { kind: "mcp", name: x.value.name, outcome: "verified" })),
          { kind: "skill", name: "simplify", outcome: "foreign" },
          { kind: "mcp", name: "claude_ai_Canva", outcome: "foreign" },
        ];
        return { provider: args.agent, items, seconds: 15 };
      }
      case "open_terminal":
        window.__TERMINAL__ = { agent: args.agent, dir: args.dir };
        return null;
      case "hook_script":
        return /\//.test(args.command) ? "/Users/demo/bin/hook.sh" : null;
      case "chat_profile": {
        await sleep(600);
        (window.__CHATS__ ??= []).push(args);
        // `window.__INVALID__`: la propuesta no es válida (y `"denied"`, por un permiso).
        if (window.__INVALID__) {
          const detail = await load(`profile-${args.id}`);
          return {
            agent: args.agent, reply: "Propongo este cambio.", files: [], actions: [], confirm: true, analysis: null, analysis_error: null, foreign: false,
            proposal: { agent: args.agent, text: detail.text + "\nx = 1\n", diff: [{ kind: "added", text: "x = 1" }], problems: ["clave desconocida `x`"], changes: [] },
            denied: window.__INVALID__ === "denied" ? [{ id: "profile", locked: false }] : [],
          };
        }
        if (/descripci[oó]n/i.test(args.message)) {
          const before = "---\nname: pr-security-check\ndescription: Revisa seguridad.\n---\nCuerpo\n";
          const after = before.replace("Revisa seguridad.", "Revisa la seguridad de un PR antes de fusionarlo; no para diffs locales.");
          return {
            agent: args.agent,
            reply: "Acoto la descripción de pr-security-check para que no se solape con reviewer.",
            proposal: null,
            files: [
              {
                area: "skill",
                target: "pr-security-check",
                location: "biblioteca personal",
                corporate: false,
                warnings: [],
                problems: [],
                changes: [
                  {
                    path: "SKILL.md",
                    before,
                    after,
                    diff: [
                      { kind: "same", text: "---" },
                      { kind: "same", text: "name: pr-security-check" },
                      { kind: "removed", text: "description: Revisa seguridad." },
                      { kind: "added", text: "description: Revisa la seguridad de un PR antes de fusionarlo; no para diffs locales." },
                      { kind: "same", text: "---" },
                    ],
                  },
                ],
              },
            ],
            actions: [
              { action: { do: "create_profile", name: "Revisión" }, summary: "Crear el perfil «Revisión»", problems: [] },
              { action: { do: "apply" }, summary: "Aplicar a Claude Code y Codex (vista previa en «Cambios»)", problems: [] },
            ],
            confirm: true,
            analysis: null,
            analysis_error: null,
          };
        }
        if (args.message.includes("?")) {
          return { agent: args.agent, reply: "El perfil tiene un subagente, ui-designer, que diseña interfaces. Usa el modelo del agente principal en Claude Code y gpt-6 con esfuerzo alto en Codex.", proposal: null };
        }
        const detail = await load(`profile-${args.id}`);
        const base = args.base ?? detail.text;
        const block = '\n[[agents]]\nname = "security-reviewer"\ndescription = "Revisa seguridad antes de cada commit"\ninstructions = "Revisa los cambios y señala riesgos."\n\n[agents.models.claude]\nmodel = "sonnet"\n';
        const text = base.replace(/\n*$/, "\n") + block;
        const oldLines = detail.text.replace(/\n$/, "").split("\n");
        const newLines = text.replace(/\n$/, "").split("\n");
        const diff = [...oldLines.map((t) => ({ kind: "same", text: t })), ...newLines.slice(oldLines.length).map((t) => ({ kind: "added", text: t }))];
        const reply = "Añado security-reviewer con Sonnet en Claude Code y dejo fmt-on-save solo en Codex, para que no se ejecute dos veces en Claude Code.\n\nSeguridad: nada que decidir.\nConflictos: resuelve el de hooks; sigue el solapamiento de pr-security-check y reviewer.";
        return {
          agent: args.agent,
          reply,
          proposal: {
            agent: args.agent,
            text,
            diff,
            problems: [],
            changes: [
              { op: "added", text: "Subagente security-reviewer · Claude Code: sonnet" },
              { op: "changed", text: "Hook fmt-on-save · PostToolUse" },
            ],
          },
          analysis: await mockAnalysis(),
          analysis_error: null,
        };
      }
      case "save_assistant_changes":
        window.__ASSISTANT_SAVE__ = args;
        return {
          files: args.files.reduce((n, f) => n + f.changes.length, 0),
          backup: "/Users/demo/.config/reins/backups/assistant-1",
          policy_archived: false,
          done: args.actions.filter((a) => a.action?.do !== "apply").map((a) => a.summary),
          failed: null,
          apply_requested: args.actions.some((a) => a.action?.do === "apply"),
          applied_backup: null,
        };
      case "analyze_proposal":
        return mockAnalysis();
      case "get_canvas":
        return structuredClone(state.canvas[args.target] ?? { version: 1, nodes: {} });
      case "save_canvas":
        state.canvas[args.target] = structuredClone(args.canvas);
        return null;
      case "clear_canvas":
        delete state.canvas[args.target];
        return null;
      case "parse_layer": {
        const detail = await load("profile-personal");
        const layer = detail.layer;
        layer.agents = [...(layer.agents ?? []), { name: "security-reviewer", description: "Revisa seguridad antes de cada commit", instructions: "Revisa los cambios y señala riesgos.", models: { claude: { model: "sonnet", effort: null } } }];
        layer.hooks = (layer.hooks ?? []).map((h) => (h.name === "fmt-on-save" ? { ...h, providers: ["codex"] } : h));
        return layer;
      }
      case "plugin:event|listen":
        listeners.set(args.handler, args.event);
        return args.handler;
      case "plugin:event|unlisten":
        listeners.delete(args.eventId);
        return null;
      case "plugin:notification|is_permission_granted":
        return true;
      case "plugin:notification|request_permission":
        return "granted";
      case "plugin:notification|notify":
        window.__NOTIFIED__ = args;
        return null;
      case "native_defaults":
        return {
          claude: { model: { value: "opus", source: "~/.claude/settings.json" }, effort: { value: null, source: "por defecto del modelo en Claude Code" } },
          codex: { model: { value: "gpt-6", source: "~/.codex/config.toml" }, effort: { value: "high", source: "~/.codex/config.toml" } },
          codex_plugin: null,
        };
      case "verify_delegation":
        await sleep(700);
        return {
          provider: args.agent, target: args.target, ok: args.target.kind === "agent",
          summary: args.target.kind === "agent" ? `Claude Code delegó la tarea en «${args.target.name}».` : args.target.kind === "codex"
            ? "Claude Code no pasó la tarea a Codex. Comprueba que el plugin oficial esté instalado y activado."
            : "Claude Code todavía delega (en general-purpose). Aplica los cambios para desactivarlo.",
          tool_available: true, agents_listed: ["ui-designer", "general-purpose"],
          delegated_to: args.target.kind === "agent" ? [args.target.name] : args.target.kind === "disabled" ? ["general-purpose"] : [],
          seconds: 7, cost_usd: 0.22,
        };
      case "instructions_preview": {
        const layer = args.draft ?? {};
        const parts = [];
        if (layer.instructions_file) parts.push({ origin: "personal", kind: "file", path: layer.instructions_file, chars: 1830, missing: false });
        if (layer.instructions) parts.push({ origin: "personal", kind: "text", path: null, chars: layer.instructions.length, missing: false });
        const destinations = (p) => [p === "claude" ? "/Users/demo/.claude/CLAUDE.md" : "/Users/demo/.codex/AGENTS.md"];
        const text = ["# Contrato personal", layer.instructions ?? ""].filter(Boolean).join("\n\n");
        return ["claude", "codex"].map((p) => ({ provider: p, parts, destinations: destinations(p), text }));
      }
      case "image_from_path":
        // PNG de 1×1 px.
        return { media_type: "image/png", data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==" };
      case "plugin:dialog|open":
        if (args?.options?.directory) return "/Users/demo/skills/mi-skill";
        return window.__NEXT_OPEN__ ?? "/Users/demo/Descargas/compartido.reins";
      case "plugin:dialog|save":
        return "/Users/demo/Escritorio/perfil.reins";
      default:
        throw `comando desconocido: ${cmd}`;
    }
  }

  // ---------------------------------------------------------------- entornos (spec 21)
  // `?envs=` elige el escenario: por defecto, Windows y Ubuntu (WSL); `split`, además Codex
  // solo en Ubuntu (aviso «Codex está en WSL»); `errors`, además una distribución WSL 1 y otra
  // cuyo CLI no se puede preparar; `single`, solo el entorno local.
  const scenario = new URLSearchParams(location.search).get("envs") ?? "two";
  const prepared = new Set();
  const environments = () => {
    if (scenario === "single") return [{ id: "local", label: "macOS", kind: "local", usable: true, ready: true, error: null }];
    const list = [
      { id: "local", label: "Windows", kind: "local", usable: true, ready: true, error: null },
      { id: "wsl:Ubuntu", label: "Ubuntu (WSL)", kind: "wsl", usable: true, ready: prepared.has("wsl:Ubuntu"), error: null },
    ];
    if (scenario === "errors") {
      list.push(
        { id: "wsl:Debian", label: "Debian (WSL)", kind: "wsl", usable: false, ready: false, error: "Debian usa WSL 1 y Reins necesita WSL 2. Conviértela con «wsl --set-version Debian 2»." },
        { id: "wsl:Fedora", label: "Fedora (WSL)", kind: "wsl", usable: true, ready: false, error: null },
      );
    }
    return list;
  };
  // Datos de cada entorno: en Ubuntu hay otro perfil activo y solo Codex.
  const forEnv = (env, cmd, value) => {
    const linux = env !== "local";
    if (cmd === "get_status") {
      for (const d of value.detections) {
        if (linux) {
          d.binary = d.provider === "codex" ? "/home/demo/.nvm/versions/node/v24.4.0/bin/codex" : null;
          d.config_dir_exists = d.provider === "codex";
        } else if (scenario === "split" && d.provider === "codex") {
          d.binary = null;
          d.config_dir_exists = false;
        }
      }
      if (linux) {
        value.active_profile = [value.active_profile[0], "Servidor"];
        value.paths = { ...value.paths, home: "/home/demo" };
        value.providers = ["codex"];
      }
    }
    if (cmd === "list_profiles" && linux) return value.map((p) => (p.active ? { ...p, name: "Servidor" } : p));
    return value;
  };
  async function route(cmd, args) {
    switch (cmd) {
      case "list_environments":
        await sleep(60);
        return environments();
      case "env_prepare":
        await sleep(args.env === "local" ? 0 : 1500);
        if (args.env === "wsl:Fedora")
          throw "falta el CLI de Linux (reins-x86_64-linux) en los recursos de la app: C:\\Program Files\\Reins\\wsl\\reins-x86_64-linux. En desarrollo, compílalo para x86_64-unknown-linux-musl y cópialo ahí, o indica su carpeta con REINS_WSL_DIR.";
        if (args.env === "wsl:Debian") throw "Debian usa WSL 1 y Reins necesita WSL 2.";
        {
          const installed = !prepared.has(args.env);
          prepared.add(args.env);
          return { installed };
        }
      case "env_call":
        (window.__ENV_CALLS__ ??= []).push(`${args.env} ${args.command}`);
        return forEnv(args.env, args.command, await invoke(args.command, args.args ?? {}));
      case "env_cancel":
        window.__ENV_CANCELLED__ = args.env;
        return null;
      case "env_host_path":
        return args.path.replace(/^([A-Za-z]):\\/, (_, d) => `/mnt/${d.toLowerCase()}/`).replace(/\\/g, "/");
      case "env_clients":
        await sleep(200);
        return args.env === "local" ? ["claude"] : ["codex"];
      case "get_status":
      case "list_profiles":
        return forEnv("local", cmd, await invoke(cmd, args));
      default:
        return invoke(cmd, args);
    }
  }

  const transformCallback = (cb) => {
    const id = nextCallback++;
    callbacks.set(id, cb);
    return id;
  };
  window.__TAURI_INTERNALS__ = { metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } }, invoke: (cmd, args) => route(cmd, args).then(localized, (err) => Promise.reject(localized(err))), transformCallback, unregisterCallback: (id) => callbacks.delete(id) };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
})();

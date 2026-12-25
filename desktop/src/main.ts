import { last, recent, remember, togglePinned, type Project } from "./recent";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
const DESKTOP_VERSION = "0.1.0";
type State = {
  status: "stopped" | "starting" | "running" | "stopping" | "failed";
  address: string;
  document_root: string;
  message: string;
  uptime_seconds: number | null;
  requests: number;
  memory_bytes: number | null;
  cpu_percent: number | null;
};
type BinaryInfo = { path: string; version: string; source: string; compatible: boolean; compatibility_message: string };
type Diagnostic = { file: string | null; line: number | null; column: number | null; message: string; stack: string[] };
type ExampleResult = { output: string; exit_code: number | null; duration_ms: number; success: boolean; diagnostic?: Diagnostic | null };
type Tab = "dashboard" | "projects" | "templates" | "examples" | "logs" | "settings" | "about";
const app = document.querySelector<HTMLDivElement>("#app")!;
let tab: Tab = "dashboard";
let binaryInfo: BinaryInfo | null = null;
let binaryError = "";
let binaryProbe: Promise<void> | null = null;
const SETTINGS_KEY = "anilang-desktop-settings";
type DesktopSettings = { theme: "system" | "light" | "dark"; port: number; logLevel: string; retention: string; executable: string };
const defaultSettings: DesktopSettings = { theme: "system", port: 18080, logLevel: "INFO", retention: "30 días", executable: "anilang" };
function loadSettings(): DesktopSettings {
  try { return { ...defaultSettings, ...JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}") }; }
  catch { return defaultSettings; }
}
function saveSettings(settings: DesktopSettings) { localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings)); }
let settingsState = loadSettings();
const tabs: [Tab, string][] = [
  ["dashboard", "Dashboard"],
  ["projects", "Proyectos recientes"],
  ["templates", "Plantillas"],
  ["examples", "Ejemplos"],
  ["logs", "Consola / Logs"],
  ["settings", "Ajustes"],
  ["about", "About"],
];
const exampleFiles: Record<string, string> = {
  Variables: "variables.php",
  Arrays: "arrays.php",
  Funciones: "functions.php",
  Objetos: "objects.php",
  Excepciones: "exceptions.php",
  "Control de flujo": "conditionals.php",
  Streams: "json.php",
  HTTP: "html.php",
  "Package manager": "stdlib-final.php",
};
function common(state: State) {
  const running = state.status === "running";
  const transitional = state.status === "starting" || state.status === "stopping";
  const statusLabel = state.status === "running" ? `ACTIVE / ${state.address}` : state.status === "starting" ? "Iniciando servidor" : state.status === "stopping" ? "Deteniendo servidor" : state.status === "failed" ? "Error del servidor" : "Servidor detenido";
  const uptime = state.uptime_seconds == null ? "—" : `${Math.floor(state.uptime_seconds / 3600).toString().padStart(2, "0")}h ${Math.floor((state.uptime_seconds % 3600) / 60).toString().padStart(2, "0")}m ${String(state.uptime_seconds % 60).padStart(2, "0")}s`;
  const memory = state.memory_bytes == null ? "—" : `${(state.memory_bytes / 1024 / 1024).toFixed(1)} MB`;
  const cpu = state.cpu_percent == null ? "—" : `${state.cpu_percent.toFixed(1)}%`;
  return `<div class="shared-status"><fieldset class="panel"><legend>Estado del Servidor</legend><div class="status-pill ${running ? "online" : "offline"}">◉ &nbsp;<strong>${statusLabel}</strong></div><div class="status-details"><span>Uptime: <b>${uptime}</b></span><span>Peticiones: <b>${running ? state.requests : "—"}</b></span><span>Memoria: <b>${running ? memory : "—"}</b> · CPU: <b>${running ? cpu : "—"}</b></span></div></fieldset><fieldset class="panel actions-panel"><legend>Acciones</legend><div class="action-grid"><button id="start" class="success" ${running || transitional ? "disabled" : ""}><span class="action-play">▶</span> Iniciar servidor</button><button id="stop" class="danger" ${running && !transitional ? "" : "disabled"}><span class="action-stop">■</span> Detener servidor</button><button id="open-web" ${running ? "" : "disabled"}>🌐 Abrir web</button><button id="show-logs">▤ Ver logs</button></div></fieldset></div>`;
}
function dashboard(s: State) {
  const live = "";
  const engine = binaryInfo?.version || (binaryError ? "No detectado" : "Detectando...");
  return `<fieldset class="panel configuration"><legend>Configuración</legend><div class="config-row"><label>Document root</label><input id="document-root" value="" readonly><button id="pick-document-root">📁 Explorar...</button></div><div class="config-row"><label>Host</label><select><option>127.0.0.1 (localhost)</option></select><label class="short-label">Puerto</label><input id="server-port" class="port" type="number" min="1" max="65535" value="${settingsState.port}"><button id="apply-server-port">⚙</button></div><div class="config-row"><label>Límite de memoria</label><select><option>512 MB</option></select><label class="engine-label">ANILang Engine</label><select><option>${engine}</option></select><button>⚙</button></div>${binaryError ? `<div class="binary-warning" role="status">ANILang no está disponible: ${binaryError}</div>` : ""}</fieldset><fieldset class="panel console-panel"><legend>Consola / Logs en vivo</legend><div class="console-toolbar"><button id="check-dashboard-example">✓ Comprobar ejemplo</button><button id="run-dashboard-example">▷ Ejecutar ejemplo</button><span>variables.php</span></div><pre id="dashboard-console" class="console">${live}</pre></fieldset>`;
}
function projects() {
  const lastProject = last(localStorage);
  const lastName = lastProject?.path.split(/[\\/]/).pop();
  return `<section class="view-card projects-view">
    <div class="view-heading"><h2>Proyectos recientes</h2>
      <button data-project="add">Añadir carpeta</button>
      <button data-project="new" class="primary-action"><i class="ico plus"></i>Nuevo proyecto</button>
    </div>${lastName ? `<p class="last-profile" role="status">Último proyecto utilizado: <strong>${lastName}</strong></p>` : ""}<div id="recent-list"></div></section>`;
}

function wireProjects(s: State) {
  const list = document.querySelector<HTMLElement>("#recent-list");
  if (!list) return;
  const items = recent(localStorage);
  if (!items.length) list.textContent = "Añade una carpeta existente o elige una plantilla para empezar.";
  for (const [index, item] of items.entries()) {
    const row = document.createElement("article");
    row.className = "project-row";
    row.dataset.index = String(index);
    const active = s.document_root === item.root && s.status === "running";
    row.innerHTML = `<div class="project-icon folder-code"></div>
      <div class="project-info"><h3></h3><span></span><em></em></div>
      <div class="project-actions">
        <button data-project="open"><i class="ico folder"></i>Abrir proyecto</button>
        <button data-project="start" ${s.status === "running" ? "disabled" : ""}><i class="ico play"></i>Iniciar servidor</button>
        <button data-project="run"><i class="ico play"></i>Ejecutar</button>
        <button data-project="terminal"><i class="ico terminal"></i>Abrir terminal</button>
        <button data-project="check" title="Comprobar sintaxis"><i class="ico check"></i>Check</button>
        <button data-project="pin" class="pin ${item.pinned ? "active" : ""}" title="${item.pinned ? "Desfijar proyecto" : "Fijar proyecto"}" aria-label="${item.pinned ? "Desfijar proyecto" : "Fijar proyecto"}"><i class="ico pin"></i></button>
        <button data-project="remove" class="delete" title="Quitar de recientes" aria-label="Quitar de recientes"><i class="ico trash"></i></button>
      </div>`;
    row.title = item.path;
    row.querySelector("h3")!.textContent = item.path.split(/[\\/]/).pop() || item.path;
    row.querySelector("span")!.textContent = "Último uso: " + new Date(item.used).toLocaleString("es-ES");
    row.querySelector("em")!.textContent = (active ? "● En ejecución" : "○ Detenido") + (item.manifest ? " · anilang.toml" : "");
    list.append(row);
  }
  let busy = false;
  list.parentElement!.onclick = async event => {
    const button = (event.target as Element).closest<HTMLButtonElement>("[data-project]");
    if (!button || busy) return;
    const action = button.dataset.project;
    if (action === "new") { tab = "templates"; render(s); return; }
    busy = true;
    try {
      const item = items[Number(button.closest<HTMLElement>("article")?.dataset.index)];
      if (action === "pin") {
        togglePinned(localStorage, item.path);
        render(s);
        return;
      }
      if (action === "remove") {
        const name = item.path.split(/[\\/]/).pop() || item.path;
        if (!window.confirm(`¿Quitar «${name}» de proyectos recientes?\nNo se eliminarán archivos del disco.`)) return;
        remember(localStorage, item, true);
      } else {
        const path = action === "add" ? await invoke<string | null>("select_folder") : item.path;
        if (!path) return;
        const project = await invoke<Project>("inspect_project", {path});
        if (action === "start") {
          await invoke("set_document_root", {path: project.root});
          await invoke("start_server");
        } else if (action === "open") {
          if (s.status !== "running") await invoke("set_document_root", {path: project.root});
          await invoke("explore_project", {path, terminal: false});
        } else if (action === "check") {
          const result = await invoke<{output: string; success: boolean}>("check_project", {path, executable: binaryInfo?.path || settingsState.executable});
          showNotice(result.success ? `Check correcto: ${result.output.trim()}` : result.output.trim(), !result.success);
        } else if (action === "run") {
          const result = await invoke<{output: string; success: boolean; exit_code: number | null; duration_ms: number}>("run_project", {path, executable: binaryInfo?.path || settingsState.executable});
          showNotice(`[RUN] ${result.success ? "OK" : "FAILED"} · exit ${result.exit_code ?? "signal"} · ${result.duration_ms} ms\n${result.output}`, !result.success);
        } else if (action !== "add") {
          await invoke("explore_project", {path, terminal: action === "terminal"});
        }
        remember(localStorage, project);
      }
      await refresh();
    } catch (error) { showError(error); }
    finally { busy = false; }
  };
}
const templateData: Record<string, { description: string; structure: string }> = {
  "Proyecto vacío": { description: "Estructura mínima inicial", structure: "mi-proyecto/\n├── anilang.toml\n└── README.md" },
  "Hello World": { description: "Ejemplo básico inicial", structure: "mi-proyecto/\n├── public/\n│   └── index.ani\n└── README.md" },
  "Sitio web": { description: "Página web con servidor estático", structure: "mi-proyecto/\n├── public/\n│   └── index.ani\n├── assets/\n└── anilang.toml" },
  "API HTTP": { description: "Servicios y endpoints REST", structure: "mi-proyecto/\n├── src/\n│   └── routes.ani\n├── public/\n└── anilang.toml" },
  "Ejemplo con arrays": { description: "Uso de arrays y colecciones", structure: "mi-proyecto/\n├── examples/\n│   └── arrays.ani\n└── README.md" },
  "Ejemplo con funciones": { description: "Llamadas y modularidad", structure: "mi-proyecto/\n├── src/\n│   └── functions.ani\n└── README.md" },
  "Ejemplo con clases": { description: "Programación orientada a objetos", structure: "mi-proyecto/\n├── src/\n│   └── classes.ani\n└── README.md" },
  "Estructura recomendada": { description: "Arquitectura estándar recomendada", structure: "mi-proyecto/\n├── public/\n│   └── index.ani\n├── src/\n├── examples/\n├── anilang.toml\n└── README.md" },
};
function templates() {
  const names = Object.keys(templateData);
  return `<section class="template-layout"><section class="view-card template-grid"><h2>Plantillas disponibles</h2>${names.map((x, i) => `<article class="template-card ${i === 0 ? "selected" : ""}" data-template="${x}"><i class="template-icon icon-${i}"></i><div><b>${x}</b><span>${templateData[x].description}</span></div></article>`).join("")}</section><section class="view-card preview"><h2>Estructura de archivos</h2><pre id="template-structure">${templateData[names[0]].structure}</pre><button id="create-project" class="primary-action"><i class="ico plus"></i>Crear proyecto</button></section></section>`;
}
const exampleData: Record<string, { title: string; description: string; file: string; code: string; output: string }> = {
  Variables: { title: "Variables y Asignación", description: "Demostración de declaración de variables y operaciones básicas.", file: "variables.php", code: `var mensaje = "¡Hola, ANILang!";\nconst PI = 3.14159;\nvar contador = 42;\nvar activo = true;\n\nimprimir(mensaje);\nimprimir("Contador: " + contador);`, output: "¡Hola, ANILang!\nContador: 42" },
  Arrays: { title: "Arrays", description: "Arrays ordenados, claves mixtas y operaciones de colección.", file: "arrays.php", code: `var items = ["compiler", "vm"];\nitems[] = "engine";\n\nimprimir(items);`, output: "[compiler, vm, engine]" },
  Funciones: { title: "Funciones", description: "Parámetros, valores de retorno y llamadas entre funciones.", file: "functions.php", code: `function greet($name) {\n  return "Hello " . $name;\n}\n\necho greet("ANILang");`, output: "Hello ANILang" },
  Objetos: { title: "Objetos", description: "Clases, propiedades, constructores y métodos.", file: "objects.php", code: `class User {\n  public $name;\n  function greet() { return "Hello " . $this->name; }\n}\n$user = new User("Ada");`, output: "Hello Ada" },
  Excepciones: { title: "Excepciones", description: "Control estructurado de errores con try, catch y finally.", file: "exceptions.php", code: `try {\n  throw new Exception("failed");\n} catch (Exception $error) {\n  echo "caught";\n}`, output: "caught" },
  "Control de flujo": { title: "Control de flujo", description: "Condicionales, bucles y control de iteraciones.", file: "conditionals.php", code: `for ($i = 0; $i < 3; $i++) {\n  echo $i;\n}`, output: "012" },
  Streams: { title: "Streams", description: "Lectura y escritura mediante streams del runtime.", file: "streams.php", code: `echo "stream ready";`, output: "stream ready" },
  HTTP: { title: "HTTP", description: "Servidor local, rutas y respuestas HTTP.", file: "http.php", code: `echo "ANILang HTTP server";`, output: "ANILang HTTP server" },
  "Package manager": { title: "Package manager", description: "Manifestos, lockfiles y validación de paquetes locales.", file: "package-manager.php", code: `echo "package manifest valid";`, output: "package manifest valid" },
};
function examples() {
  const names = Object.keys(exampleData);
  const first = exampleData[names[0]];
  return `<section class="examples-layout"><aside class="view-card categories"><div class="view-heading"><h2>Categorías</h2><input id="example-search" placeholder="Buscar..."></div>${names.map((x, i) => `<button class="category ${i === 0 ? "selected" : ""}" data-category="${x}" data-file="${exampleData[x].file}">‹› &nbsp;${x}</button>`).join("")}</aside><section class="view-card example-detail"><div class="view-heading"><div><h2 id="example-title">Ejemplo: ${first.title}</h2><p id="example-description">${first.description}</p></div><div><button id="check-example">✓ Check</button><button id="compile-example">⚙ Compile</button><button id="test-example">✓ Test</button><button id="copy-example">▣ Copy</button><button id="open-example">↗ Open</button><button id="run-example" class="success" data-example="${first.file}">▷ Run</button></div></div><pre id="example-code" class="code-block">${first.code}</pre><h2>Salida / Output</h2><pre id="example-output" class="console"></pre></section></section>`;
}
const levels = ["Todos", "Info", "Warning", "Error", "HTTP"];
function logs() {
  return `<section class="view-card logs-view"><div class="view-heading"><h2>Consola del servidor</h2><select id="origin" aria-label="Origen"><option value="">Ambos canales</option><option>stdout</option><option>stderr</option></select><input id="log-search" placeholder="Buscar logs..."></div><div class="filters">${levels.map(level => `<button data-level="${level}">${level}</button>`).join("")}<button id="clear-logs">Limpiar</button><button id="auto">Auto-scroll</button><button id="copy-log">Copiar</button><button id="export-log">Exportar</button></div><div id="server-diagnostic" class="server-diagnostic" hidden></div><pre id="log-output" class="console large"></pre></section>`;
}

let generation = 0;
async function updateLogs(clear = false) {
  const output = document.querySelector<HTMLElement>("#log-output, .console-panel pre");
  if (!output) return;
  const id = ++generation;
  const events = await invoke<[number,string,string][]>("server_logs", {clear});
  if (id !== generation || !output.isConnected) return;
  const query = document.querySelector<HTMLInputElement>("#log-search")?.value.toLowerCase();
  const origin = document.querySelector<HTMLSelectElement>("#origin")?.value;
  const selected = output.dataset.level || "Todos";
  const counts = new Map<string,number>();
  const lines = [];
  for (const [time, channel, message] of events) {
    if (origin && origin !== channel) continue;
    const line = `[${new Date(time).toLocaleTimeString("es-ES")}] [${channel}] ${message}`;
    if (query && !line.toLowerCase().includes(query)) continue;
    const level = /\b(error|fatal|panic)\b/i.test(message) ? "Error"
      : /\bwarn(ing)?\b/i.test(message) ? "Warning"
      : /\b(HTTP|GET|POST|PUT|DELETE|PATCH|HEAD)\b/.test(message) ? "HTTP" : "Info";
    for (const key of ["Todos",level]) counts.set(key,(counts.get(key) || 0)+1);
    if (selected === "Todos" || selected === level) lines.push(line);
  }
  document.querySelectorAll<HTMLButtonElement>("[data-level]").forEach(button => {
    const name = button.dataset.level!;
    button.textContent = `${name} (${counts.get(name) || 0})`;
    button.classList.toggle("selected",name === selected);
  });
  const content = lines.join("\n");
  const diagnostic = await invoke<Diagnostic | null>("latest_server_diagnostic");
  const diagnosticPanel = document.querySelector<HTMLElement>("#server-diagnostic");
  if (diagnosticPanel) {
    const location = diagnostic?.file ? `${diagnostic.file}${diagnostic.line ? `:${diagnostic.line}` : ""}${diagnostic.column ? `:${diagnostic.column}` : ""}` : "Servidor";
    diagnosticPanel.hidden = !diagnostic;
    diagnosticPanel.textContent = diagnostic ? `[DIAGNÓSTICO] ${location}\n${diagnostic.message}${diagnostic.stack.length ? `\n${diagnostic.stack.join("\n")}` : ""}` : "";
  }
  if (output.textContent !== content) {
    output.textContent = content;
    if (output.dataset.paused !== "yes") output.scrollTop = output.scrollHeight;
  }
}
function settings() {
  return `<section class="view-card settings-view"><h2>Configuración de la aplicación</h2><div class="settings-grid"><section><h3>Tema y Red</h3><div class="setting-row"><label>Tema</label><select id="setting-theme"><option value="system" ${settingsState.theme === "system" ? "selected" : ""}>Automático del sistema</option><option value="light" ${settingsState.theme === "light" ? "selected" : ""}>Claro</option><option value="dark" ${settingsState.theme === "dark" ? "selected" : ""}>Oscuro</option></select></div><div class="setting-row"><label>Puerto por defecto</label><input id="setting-port" type="number" value="${settingsState.port}"></div><h3>Logs y Actualizaciones</h3><div class="setting-row"><label>Nivel de logs</label><select id="setting-level"><option ${settingsState.logLevel === "INFO" ? "selected" : ""}>INFO</option><option ${settingsState.logLevel === "WARNING" ? "selected" : ""}>WARNING</option><option ${settingsState.logLevel === "ERROR" ? "selected" : ""}>ERROR</option></select></div><div class="setting-row"><label>Retención de logs</label><select id="setting-retention"><option ${settingsState.retention === "30 días" ? "selected" : ""}>30 días</option><option>7 días</option><option>90 días</option></select></div><label class="check-row"><input type="checkbox"> Buscar actualizaciones automáticamente</label></section><section><h3>Rutas y Directorios</h3><div class="setting-row"><label>Binario de Anilang</label><input id="setting-executable" value="anilang"/><button><i class="ico folder"></i>Explorar...</button></div><div class="setting-row"><label>Directorio de proyectos</label><input value="./projects"/><button><i class="ico folder"></i>Explorar...</button></div><h3>Notificaciones</h3><label class="check-row"><input type="checkbox"> Mostrar notificaciones en la bandeja del sistema</label><fieldset class="shortcuts"><legend>Atajos de teclado</legend><div>Iniciar / Detener servidor: <b>Ctrl + S</b></div><div>Abrir web: <b>Ctrl + O</b></div><div>Ver logs: <b>Ctrl + L</b></div><div>Abrir ajustes: <b>Ctrl + ,</b></div></fieldset><div class="settings-actions"><button class="primary-action" id="save-settings">Guardar cambios</button><button id="cancel-settings">Cancelar</button></div></section></div></section>`;
}
function about() {
  const version = binaryInfo?.version || "No detectado";
  const source = binaryInfo?.source || "No disponible";
  const compatibility = binaryInfo ? (binaryInfo.compatible ? "Compatible" : binaryInfo.compatibility_message) : "Binario pendiente";
  return `<section class="view-card about-view"><h2>Acerca de / About</h2><div class="about-grid"><section class="about-brand"><div class="about-identity"><img class="about-logo-image" src="/assets/branding/anilang-trans.png" alt="ANILang"><div><h1>ANILang Control Center</h1><p>Versión v${DESKTOP_VERSION}</p><p>ANILang CLI ${version}</p></div></div><p>Entorno de desarrollo local y panel de control para el lenguaje de programación ANILang. Administra servidores, proyectos, plantillas y ejemplos desde una única aplicación nativa.</p><p>El Control Center conecta la experiencia visual con el compilador, la máquina virtual, el motor de ejecución y el servidor HTTP de ANILang.</p><p>Licencia: Apache License 2.0<br>© 2026 Mario Ramos · ANILang Project</p></section><section class="system-info"><h3>Información del sistema y compilación</h3><div>Tecnología: <b>Rust + Tauri</b></div><div>Motor: <b>${version}</b></div><div>Origen: <b>${source}</b></div><div>Compatibilidad CLI: <b>${compatibility}</b></div><div>Arquitectura: <b>Native desktop build</b></div><div>Estado: <b>${binaryInfo?.compatible ? "Listo para desarrollo" : "Revisión necesaria"}</b></div><div>Runtime: <b>Compiler · Bytecode VM</b></div><div class="about-actions"><button id="open-docs"><i class="ico book"></i>Documentación</button><button id="open-repository"><i class="ico github"></i>Repositorio GitHub</button><button id="check-updates"><i class="ico refresh"></i>Buscar actualizaciones</button><button id="copy-system"><i class="ico copy"></i>Copiar info del sistema</button></div></section></div><div class="about-capabilities"><h3>Qué puedes hacer con ANILang</h3><div class="capability-grid"><div><b>Servidor local</b><span>Inicia y detén el servidor HTTP, abre el sitio y consulta su estado.</span></div><div><b>Proyectos</b><span>Organiza proyectos recientes y accede rápidamente a sus herramientas.</span></div><div><b>Plantillas</b><span>Crea una base para sitios web, APIs, arrays, funciones y clases.</span></div><div><b>Lenguaje y runtime</b><span>Prueba ejemplos, inspecciona logs y trabaja con el compilador nativo.</span></div></div></div></section>`;
}
function render(s: State) {
  document.documentElement.dataset.theme = settingsState.theme;
  app.innerHTML = `<div class="window-shell"><header class="titlebar" data-tauri-drag-region><img class="titlebar-logo-image" src="/assets/branding/anilang-icon.png" alt=""><strong>ANILang Control Center - v${DESKTOP_VERSION}</strong><span class="window-actions"><button id="minimize">−</button><button id="maximize">□</button><button id="close">×</button></span></header><header class="app-header"><img class="header-logo-image" src="/assets/branding/anilang-icon.png" alt=""><strong>ANILang Control Center</strong><span class="environment">Local Development Environment v${DESKTOP_VERSION}</span></header><main class="dashboard"><div id="ui-error" class="ui-error" hidden></div>${common(s)}<nav class="tabs">${tabs.map(([id, label]) => `<button data-tab="${id}" class="${tab === id ? "active" : ""}">${label}</button>`).join("")}</nav>${tab === "dashboard" ? dashboard(s) : tab === "projects" ? projects() : tab === "templates" ? templates() : tab === "examples" ? examples() : tab === "logs" ? logs() : tab === "settings" ? settings() : about()}</main><footer>Listo • Servidor ${s.status === "running" ? "ejecutándose" : "detenido"} en puerto 18080 • ANILang v${DESKTOP_VERSION}</footer></div>`;
  wire(s);
  if (tab === "examples") void populateRealExamples();
}
function showError(error: unknown) {
  showNotice(String(error), true);
}
function formatDiagnostic(result: ExampleResult): string {
  if (!result.diagnostic) return result.output;
  const d = result.diagnostic;
  const location = d.file ? `${d.file}${d.line == null ? "" : `:${d.line}`}${d.column == null ? "" : `:${d.column}`}` : "ubicación desconocida";
  const stack = d.stack.length ? `\nStack:\n${d.stack.join("\n")}` : "";
  return `[DIAGNÓSTICO] ${location}\n${d.message}${stack}\n\n${result.output}`;
}
function showNotice(message: string, isError = false) {
  const banner = document.querySelector<HTMLElement>("#ui-error");
  if (!banner) return;
  banner.hidden = false;
  banner.classList.toggle("success", !isError);
  banner.innerHTML = `${isError ? "<strong>Error:</strong> " : ""}${message} <button aria-label="Cerrar mensaje">×</button>`;
  banner.querySelector("button")?.addEventListener("click", () => { banner.hidden = true; });
}
async function populateRealExamples() {
  const categories = document.querySelector<HTMLElement>(".categories");
  if (!categories || categories.dataset.loaded === "true") return;
  try {
    const files = await invoke<string[]>("list_examples");
    const existing = new Set(Array.from(categories.querySelectorAll<HTMLButtonElement>(".category")).map((button) => button.dataset.file));
    for (const file of files) {
      if (existing.has(file)) continue;
      const label = file.replace(/\.(php|ani)$/, "").replace(/[-_]/g, " ");
      const button = document.createElement("button");
      button.className = "category real-example";
      button.dataset.category = label;
      button.dataset.file = file;
      button.textContent = `‹›  ${label}`;
      categories.append(button);
      button.addEventListener("click", () => selectRealExample(button, file, label));
    }
    categories.dataset.loaded = "true";
  } catch (error) {
    console.error("Could not load examples", error);
  }
}
async function selectRealExample(button: HTMLButtonElement, file: string, label: string) {
  document.querySelectorAll(".category").forEach((item) => item.classList.remove("selected"));
  button.classList.add("selected");
  try {
    const code = await invoke<string>("read_example", { name: file });
    document.querySelector<HTMLElement>("#example-title")!.textContent = `Ejemplo: ${label}`;
    document.querySelector<HTMLElement>("#example-description")!.textContent = `Ejemplo ejecutable del catálogo oficial (${file}).`;
    document.querySelector<HTMLElement>("#example-code")!.textContent = code;
    document.querySelector<HTMLElement>("#example-output")!.textContent = "";
    const run = document.querySelector<HTMLButtonElement>("#run-example");
    if (run) run.dataset.example = file;
  } catch (error) {
    console.error("Could not read example", error);
  }
}
function wire(s: State) {
  wireProjects(s);
  const settingsRows = document.querySelectorAll<HTMLElement>(".settings-view .settings-grid section:nth-child(2) .setting-row");
  const executableInput = settingsRows[0]?.querySelector<HTMLInputElement>("input");
  const projectDirectoryInput = settingsRows[1]?.querySelector<HTMLInputElement>("input");
  if (executableInput) executableInput.value = settingsState.executable;
  settingsRows[0]?.querySelector<HTMLButtonElement>("button")?.addEventListener("click", async () => {
    try { const selected = await invoke<string | null>("select_file"); if (selected && executableInput) executableInput.value = selected; }
    catch (error) { showError(error); }
  });
  settingsRows[1]?.querySelector<HTMLButtonElement>("button")?.addEventListener("click", async () => {
    try { const selected = await invoke<string | null>("select_folder"); if (selected && projectDirectoryInput) projectDirectoryInput.value = selected; }
    catch (error) { showError(error); }
  });
  const rootField = document.querySelector<HTMLInputElement>("#document-root");
  if (rootField) rootField.value = s.document_root;
  document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach(
    (b) =>
      (b.onclick = () => {
        tab = b.dataset.tab as Tab;
        render(s);
      }),
  );
  document.querySelector<HTMLButtonElement>("#pick-document-root")?.addEventListener("click", async () => {
    let selected: string | null;
    try { selected = await invoke<string | null>("select_folder"); } catch (error) { showError(error); return; }
    const input = document.querySelector<HTMLInputElement>("#document-root");
    if (selected && input) {
      try {
        await invoke("set_document_root", { path: selected });
        input.value = selected;
        await refresh();
      } catch (error) { showError(error); }
    }
  });
  document.querySelector<HTMLButtonElement>("#apply-server-port")?.addEventListener("click", async () => {
    const port = Number(document.querySelector<HTMLInputElement>("#server-port")?.value);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      showError("El puerto debe ser un número entero entre 1 y 65535.");
      return;
    }
    try {
      await invoke("set_port", { port });
      settingsState = { ...settingsState, port };
      saveSettings(settingsState);
      await refresh();
    } catch (error) { showError(error); }
  });
  document.querySelector<HTMLButtonElement>("#save-settings")?.addEventListener("click", async () => {
    const executable = document.querySelector<HTMLInputElement>("#setting-executable")?.value.trim();
    const port = Number(document.querySelector<HTMLInputElement>("#setting-port")?.value || 18080);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      showError("El puerto debe ser un número entero entre 1 y 65535.");
      return;
    }
    if (executable) {
      try { await invoke("set_executable", { path: executable }); } catch (error) { showError(error); return; }
    }
    settingsState = { theme: (document.querySelector<HTMLSelectElement>("#setting-theme")?.value || "system") as DesktopSettings["theme"], port, logLevel: document.querySelector<HTMLSelectElement>("#setting-level")?.value || "INFO", retention: document.querySelector<HTMLSelectElement>("#setting-retention")?.value || "30 días", executable: executable || settingsState.executable };
    if (projectDirectoryInput?.value.trim()) localStorage.setItem("anilang-project-directory", projectDirectoryInput.value.trim());
    saveSettings(settingsState);
    tab = "dashboard";
    render(s);
  });
  document.querySelector<HTMLButtonElement>("#cancel-settings")?.addEventListener("click", () => {
    tab = "dashboard";
    render(s);
  });
  document.querySelector<HTMLButtonElement>("#check-updates")?.addEventListener("click", (event) => {
    (event.currentTarget as HTMLButtonElement).textContent = "✓ No hay actualizaciones";
  });
  document.querySelector<HTMLButtonElement>("#copy-system")?.addEventListener("click", async (event) => {
    await navigator.clipboard?.writeText(`ANILang Control Center v${DESKTOP_VERSION}\nANILang CLI ${version}\nRust + Tauri`);
    (event.currentTarget as HTMLButtonElement).textContent = "✓ Información copiada";
  });
  document.querySelector<HTMLButtonElement>("#open-docs")?.addEventListener("click", () => {
    window.open("https://marrionesa.github.io/ANILang/", "_blank", "noopener,noreferrer");
  });
  document.querySelector<HTMLButtonElement>("#open-repository")?.addEventListener("click", () => {
    window.open("https://github.com/marrionesa/ANILang", "_blank", "noopener,noreferrer");
  });
  document.querySelectorAll<HTMLButtonElement>(".category").forEach(
    (b) =>
      (b.onclick = () => {
        document
          .querySelectorAll(".category")
          .forEach((x) => x.classList.remove("selected"));
        b.classList.add("selected");
        const category = b.dataset.category || "Variables";
        const data = exampleData[category] || exampleData.Variables;
        const title = document.querySelector<HTMLElement>("#example-title");
        const description = document.querySelector<HTMLElement>("#example-description");
        const code = document.querySelector<HTMLElement>("#example-code");
        const output = document.querySelector<HTMLElement>("#example-output");
        if (title) title.textContent = `Ejemplo: ${data.title}`;
        if (description) description.textContent = data.description;
        if (code) code.textContent = data.code;
        if (output) output.textContent = "";
        const run = document.querySelector<HTMLButtonElement>("#run-example");
        if (run)
          run.dataset.example = data.file;
      }),
  );
  document.querySelector<HTMLInputElement>("#example-search")?.addEventListener("input", (event) => {
    const query = (event.target as HTMLInputElement).value.toLowerCase();
    document.querySelectorAll<HTMLButtonElement>(".category").forEach((button) => {
      button.hidden = !button.dataset.category?.toLowerCase().includes(query);
    });
  });
  const output = document.querySelector<HTMLElement>("#log-output");
  if (output) {
    const sync = () => void updateLogs().catch(showError);
    document.querySelector("#log-search")!.addEventListener("input",sync);
    document.querySelector("#origin")!.addEventListener("change",sync);
    document.querySelectorAll<HTMLButtonElement>("[data-level]").forEach(button => {
      button.onclick = () => { output.dataset.level = button.dataset.level; sync(); };
    });
    document.querySelector("#clear-logs")!.addEventListener("click", () => void updateLogs(true).catch(showError));
    const auto = document.querySelector<HTMLButtonElement>("#auto")!;
    auto.classList.add("selected");
    auto.onclick = () => {
      const active = auto.classList.toggle("selected");
      output.dataset.paused = active ? "no" : "yes";
      if (active) output.scrollTop = output.scrollHeight;
    };
    document.querySelector("#copy-log")!.addEventListener("click", () =>
      navigator.clipboard.writeText(output.textContent || "").catch(showError));
    document.querySelector("#export-log")!.addEventListener("click", () => {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([output.textContent || ""],{type:"text/plain"}));
      link.download = "anilang.log";
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href),1000);
    });
  }
  void updateLogs().catch(showError);
  document.querySelectorAll<HTMLElement>(".template-card").forEach((card) =>
    card.addEventListener("click", () => {
      document
        .querySelectorAll(".template-card")
        .forEach((x) => x.classList.remove("selected"));
      card.classList.add("selected");
      const selected = card.dataset.template || "Proyecto vacío";
      const structure = document.querySelector<HTMLElement>("#template-structure");
      if (structure) structure.textContent = templateData[selected]?.structure || templateData["Proyecto vacío"].structure;
    }),
  );
  document
    .querySelector<HTMLButtonElement>("#create-project")
      ?.addEventListener("click", async () => {
        const template = document.querySelector<HTMLElement>(".template-card.selected")?.dataset.template || "Proyecto vacío";
        const name = window.prompt("Nombre del proyecto", "mi-proyecto")?.trim();
        if (!name) return;
        try {
          const destination = await invoke<string | null>("select_folder");
          if (!destination) return;
          const project = await invoke<Project>("create_project", { template, name, destination });
          remember(localStorage, project);
          if (s.status !== "running") await invoke("set_document_root", { path: project.root });
          await refresh();
          tab = "projects";
          render(s);
        } catch (error) {
          showError(error);
        }
      });
  const executeExample = async (operation: "run" | "check" | "compile" | "test") => {
    const button = document.querySelector<HTMLButtonElement>("#run-example");
    const name = button?.dataset.example || "variables.php";
    try {
      const result = operation === "run" || operation === "check"
        ? await invoke<ExampleResult>("run_example", { name, checkOnly: operation === "check" })
        : await invoke<ExampleResult>("run_cli_operation", { operation, name });
      const output = document.querySelector<HTMLElement>("#example-output");
      if (output) output.textContent = `[${operation.toUpperCase()}] ${result.success ? "OK" : "FAILED"} · exit ${result.exit_code ?? "signal"} · ${result.duration_ms} ms\n${formatDiagnostic(result)}`;
    } catch (error) {
      showError(error);
    }
  };
  document.querySelector<HTMLButtonElement>("#check-example")?.addEventListener("click", () => void executeExample("check"));
  document.querySelector<HTMLButtonElement>("#compile-example")?.addEventListener("click", () => void executeExample("compile"));
  document.querySelector<HTMLButtonElement>("#test-example")?.addEventListener("click", () => void executeExample("test"));
  document.querySelector<HTMLButtonElement>("#copy-example")?.addEventListener("click", async (event) => {
    const code = document.querySelector<HTMLElement>("#example-code")?.textContent || "";
    await navigator.clipboard?.writeText(code);
    (event.currentTarget as HTMLButtonElement).textContent = "✓ Copied";
    window.setTimeout(() => ((event.currentTarget as HTMLButtonElement).textContent = "▣ Copy"), 1200);
  });
  document.querySelector<HTMLButtonElement>("#open-example")?.addEventListener("click", async () => {
    const run = document.querySelector<HTMLButtonElement>("#run-example");
    const name = run?.dataset.example || "variables.php";
    try { await invoke("open_example", { name }); } catch (error) { console.error("Could not open example", error); }
  });
  document.querySelector<HTMLButtonElement>("#run-example")?.addEventListener("click", () => void executeExample("run"));
  document
    .querySelector<HTMLButtonElement>("#start")
    ?.addEventListener("click", async () => {
      if (s.status !== "stopped" && s.status !== "failed") return;
      try { await invoke("start_server"); await refresh(); } catch (error) { showError(error); }
    });
  document
    .querySelector<HTMLButtonElement>("#stop")
    ?.addEventListener("click", async () => {
      if (s.status !== "running") return;
      try { await invoke("stop_server"); await refresh(); } catch (error) { showError(error); }
    });
  document
    .querySelector<HTMLButtonElement>("#show-logs")
    ?.addEventListener("click", () => {
      tab = "logs";
      render(s);
    });
  document
    .querySelector<HTMLButtonElement>("#open-web")
    ?.addEventListener("click", async () => {
      try { await invoke("open_server_url"); } catch (error) { showError(error); }
    });
  const runDashboardExample = async (checkOnly: boolean, event: Event) => {
    const button = event.currentTarget as HTMLButtonElement;
    button.disabled = true;
    try {
      const result = await invoke<ExampleResult>("run_example", { name: "variables.php", checkOnly });
      const output = document.querySelector<HTMLElement>("#dashboard-console");
      const operation = checkOnly ? "CHECK" : "RUN";
      if (output) output.textContent = `[${operation}] ${result.success ? "OK" : "FAILED"} · exit ${result.exit_code ?? "signal"} · ${formatDiagnostic(result)}`;
    } catch (error) {
      showError(error);
    } finally {
      button.disabled = false;
    }
  };
  document.querySelector<HTMLButtonElement>("#check-dashboard-example")?.addEventListener("click", (event) => void runDashboardExample(true, event));
  document.querySelector<HTMLButtonElement>("#run-dashboard-example")?.addEventListener("click", (event) => void runDashboardExample(false, event));
  document
    .querySelector<HTMLButtonElement>("#minimize")
    ?.addEventListener("click", () => getCurrentWindow().minimize());
  document
    .querySelector<HTMLButtonElement>("#maximize")
    ?.addEventListener("click", () => getCurrentWindow().toggleMaximize());
  document
    .querySelector<HTMLButtonElement>("#close")
    ?.addEventListener("click", () => getCurrentWindow().close());
  document
    .querySelector<HTMLElement>(".titlebar")
    ?.addEventListener("mousedown", (e) => {
      if (!(e.target as HTMLElement).closest("button"))
        void getCurrentWindow().startDragging();
    });
}
async function refresh() {
  const state = await invoke<State>("runtime_state");
  render(state);
  if (!binaryInfo && !binaryError && !binaryProbe) {
    binaryProbe = invoke<BinaryInfo>("detect_anilang")
      .then((info) => { binaryInfo = info; })
      .catch((error) => { binaryError = String(error); })
      .finally(() => { binaryProbe = null; render(state); });
  }
}

window.addEventListener("keydown", async (event) => {
  if (!event.ctrlKey || event.altKey || event.metaKey) return;
  const target = event.target as HTMLElement | null;
  if (target?.matches("input, textarea, select")) return;
  const key = event.key.toLowerCase();
  if (!(key === "s" || key === "o" || key === "l" || event.key === ",")) return;
  event.preventDefault();
  try {
    if (key === "s") {
      const state = await invoke<State>("runtime_state");
      if (state.status !== "running" && state.status !== "stopped") return;
      await invoke(state.status === "running" ? "stop_server" : "start_server");
    } else if (key === "o") {
      await invoke("open_server_url");
    } else if (key === "l") {
      tab = "logs";
    } else {
      tab = "settings";
    }
    await refresh();
  } catch (error) {
    showError(error);
  }
});

refresh();
window.setInterval(() => {
  if (tab === "dashboard") void refresh();
  if (tab === "logs") void updateLogs().catch(showError);
}, 1000);

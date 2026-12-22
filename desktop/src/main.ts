import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
type State = {
  status: "stopped" | "running";
  address: string;
  document_root: string;
  message: string;
  uptime_seconds: number | null;
};
type ExampleResult = { output: string; exit_code: number | null; duration_ms: number; success: boolean };
type Tab = "dashboard" | "projects" | "templates" | "examples" | "logs" | "settings" | "about";
const app = document.querySelector<HTMLDivElement>("#app")!;
let tab: Tab = "dashboard";
const SETTINGS_KEY = "anilang-desktop-settings";
type DesktopSettings = { theme: "system" | "light" | "dark"; port: number; logLevel: string; retention: string };
const defaultSettings: DesktopSettings = { theme: "system", port: 18080, logLevel: "INFO", retention: "30 días" };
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
  const uptime = state.uptime_seconds == null ? "—" : `${Math.floor(state.uptime_seconds / 3600).toString().padStart(2, "0")}h ${Math.floor((state.uptime_seconds % 3600) / 60).toString().padStart(2, "0")}m ${String(state.uptime_seconds % 60).padStart(2, "0")}s`;
  return `<div class="shared-status"><fieldset class="panel"><legend>Estado del Servidor</legend><div class="status-pill ${running ? "online" : "offline"}">◉ &nbsp;<strong>${running ? `ACTIVE / ${state.address}` : "Servidor detenido"}</strong></div><div class="status-details"><span>Uptime: <b>${uptime}</b></span><span>Peticiones: <b>—</b></span><span>Memoria: <b>—</b></span></div></fieldset><fieldset class="panel actions-panel"><legend>Acciones</legend><div class="action-grid"><button id="start" class="success" ${running ? "disabled" : ""}><span class="action-play">▶</span> Iniciar servidor</button><button id="stop" class="danger" ${running ? "" : "disabled"}><span class="action-stop">■</span> Detener servidor</button><button id="open-web">🌐 Abrir web</button><button id="show-logs">▤ Ver logs</button></div></fieldset></div>`;
}
function dashboard(s: State) {
  const live = s.status === "running" ? `${s.message}\n[INFO] Servidor ANILang preparado en ${s.address}\n[INFO] Escuchando nuevas conexiones...` : "";
  return `<fieldset class="panel configuration"><legend>Configuración</legend><div class="config-row"><label>Document root</label><input id="document-root" value="${s.document_root}" readonly><button id="pick-document-root">📁 Explorar...</button></div><div class="config-row"><label>Host</label><select><option>127.0.0.1 (localhost)</option></select><label class="short-label">Puerto</label><input id="server-port" class="port" type="number" min="1" max="65535" value="${settingsState.port}"><button id="apply-server-port">⚙</button></div><div class="config-row"><label>Límite de memoria</label><select><option>512 MB</option></select><label class="engine-label">ANILang Engine</label><select><option>v1.2.4 (Stable)</option></select><button>⚙</button></div></fieldset><fieldset class="panel console-panel"><legend>Consola / Logs en vivo</legend><pre class="console">${live}</pre></fieldset>`;
}
function projects() {
  return `<section class="view-card projects-view"><div class="view-heading"><h2>Proyectos recientes</h2><button class="primary-action"><i class="ico plus"></i>Nuevo proyecto</button></div>${["ANILang Website", "Demo Arrays", "API HTTP Local"].map((p, i) => `<article class="project-row"><div class="project-icon folder-code"></div><div class="project-info"><h3>${p}</h3><span><i class="ico clock"></i>Último uso: ${i ? "ayer" : "hace 2 minutos"}</span><em>● Servidor detenido</em></div><div class="project-actions"><button><i class="ico folder"></i>Abrir proyecto</button><button><i class="ico play"></i>Iniciar servidor</button><button><i class="ico terminal"></i>Abrir terminal</button><button class="delete" aria-label="Eliminar proyecto" title="Eliminar proyecto"><i class="ico trash"></i></button></div></article>`).join("")}</section>`;
}
const templateData: Record<string, { description: string; structure: string }> = {
  "Proyecto vacío": { description: "Estructura mínima inicial", structure: "mi-proyecto/\n├── anilang.toml\n└── README.md" },
  "Hello World": { description: "Ejemplo básico inicial", structure: "mi-proyecto/\n├── public/\n│   └── index.ani\n└── README.md" },
  "Sitio web": { description: "Página web con servidor estático", structure: "mi-proyecto/\n├── public/\n│   └── index.ani\n├── assets/\n└── anilang.toml" },
  "API HTTP": { description: "Servicios y endpoints REST", structure: "mi-proyecto/\n├── src/\n│   └── routes.ani\n├── public/\n└── anilang.toml" },
  "Ejemplo con arrays": { description: "Uso de arrays y colecciones", structure: "mi-proyecto/\n├── examples/\n│   └── arrays.php\n└── README.md" },
  "Ejemplo con funciones": { description: "Llamadas y modularidad", structure: "mi-proyecto/\n├── src/\n│   └── functions.php\n└── README.md" },
  "Ejemplo con clases": { description: "Programación orientada a objetos", structure: "mi-proyecto/\n├── src/\n│   └── classes.php\n└── README.md" },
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
  return `<section class="examples-layout"><aside class="view-card categories"><div class="view-heading"><h2>Categorías</h2><input id="example-search" placeholder="Buscar..."></div>${names.map((x, i) => `<button class="category ${i === 0 ? "selected" : ""}" data-category="${x}" data-file="${exampleData[x].file}">‹› &nbsp;${x}</button>`).join("")}</aside><section class="view-card example-detail"><div class="view-heading"><div><h2 id="example-title">Ejemplo: ${first.title}</h2><p id="example-description">${first.description}</p></div><div><button id="check-example">✓ Check</button><button id="copy-example">▣ Copy</button><button id="open-example">↗ Open</button><button class="success" data-example="${first.file}">▷ Run</button></div></div><pre id="example-code" class="code-block">${first.code}</pre><h2>Salida / Output</h2><pre id="example-output" class="console"></pre></section></section>`;
}
function logs(s: State) {
  const live = s.status === "running" ? `${s.message}\n[INFO] Servidor activo en ${s.address}` : "";
  return `<section class="view-card logs-view"><div class="view-heading"><h2>Consola de eventos y logs en tiempo real</h2><input id="log-search" placeholder="⌕ Buscar logs..."></div><div class="filters"><button class="selected">Todos (142)</button><button>Info (84)</button><button>Warning (3)</button><button>Error (1)</button><button>HTTP (54)</button><button id="clear-logs">Limpiar</button><button>Auto-scroll</button><button>Exportar</button></div><pre id="log-output" class="console large">${live}</pre></section>`;
}
function settings() {
  return `<section class="view-card settings-view"><h2>Configuración de la aplicación</h2><div class="settings-grid"><section><h3>Tema y Red</h3><div class="setting-row"><label>Tema</label><select id="setting-theme"><option value="system" ${settingsState.theme === "system" ? "selected" : ""}>Automático del sistema</option><option value="light" ${settingsState.theme === "light" ? "selected" : ""}>Claro</option><option value="dark" ${settingsState.theme === "dark" ? "selected" : ""}>Oscuro</option></select></div><div class="setting-row"><label>Puerto por defecto</label><input id="setting-port" type="number" value="${settingsState.port}"></div><h3>Logs y Actualizaciones</h3><div class="setting-row"><label>Nivel de logs</label><select id="setting-level"><option ${settingsState.logLevel === "INFO" ? "selected" : ""}>INFO</option><option ${settingsState.logLevel === "WARNING" ? "selected" : ""}>WARNING</option><option ${settingsState.logLevel === "ERROR" ? "selected" : ""}>ERROR</option></select></div><div class="setting-row"><label>Retención de logs</label><select id="setting-retention"><option ${settingsState.retention === "30 días" ? "selected" : ""}>30 días</option><option>7 días</option><option>90 días</option></select></div><label class="check-row"><input type="checkbox"> Buscar actualizaciones automáticamente</label></section><section><h3>Rutas y Directorios</h3><div class="setting-row"><label>Binario de Anilang</label><input value="anilang"/><button><i class="ico folder"></i>Explorar...</button></div><div class="setting-row"><label>Directorio de proyectos</label><input value="./projects"/><button><i class="ico folder"></i>Explorar...</button></div><h3>Notificaciones</h3><label class="check-row"><input type="checkbox"> Mostrar notificaciones en la bandeja del sistema</label><fieldset class="shortcuts"><legend>Atajos de teclado</legend><div>Iniciar / Detener servidor: <b>Ctrl + S</b></div><div>Abrir web: <b>Ctrl + O</b></div><div>Ver logs: <b>Ctrl + L</b></div><div>Abrir ajustes: <b>Ctrl + ,</b></div></fieldset><div class="settings-actions"><button class="primary-action" id="save-settings">Guardar cambios</button><button id="cancel-settings">Cancelar</button></div></section></div></section>`;
}
function about() {
  return `<section class="view-card about-view"><h2>Acerca de / About</h2><div class="about-grid"><section class="about-brand"><div class="about-identity"><img class="about-logo-image" src="/assets/branding/anilang-trans.png" alt="ANILang"><div><h1>ANILang Control Center</h1><p>Versión v1.0.0</p><p>ANILang CLI v0.4.2</p></div></div><p>Entorno de desarrollo local y panel de control para el lenguaje de programación ANILang. Administra servidores, proyectos, plantillas y ejemplos desde una única aplicación nativa.</p><p>El Control Center conecta la experiencia visual con el compilador, la máquina virtual, el motor de ejecución y el servidor HTTP de ANILang.</p><p>Licencia: Apache License 2.0<br>© 2026 Mario Ramos · ANILang Project</p></section><section class="system-info"><h3>Información del sistema y compilación</h3><div>Tecnología: <b>Rust + Tauri</b></div><div>Motor: <b>ANILang Engine v1.2.4 (Stable)</b></div><div>Arquitectura: <b>Native desktop build</b></div><div>Estado: <b>Listo para desarrollo</b></div><div>Runtime: <b>Compiler · Bytecode VM</b></div><div class="about-actions"><button><i class="ico book"></i>Documentación</button><button><i class="ico github"></i>Repositorio GitHub</button><button id="check-updates"><i class="ico refresh"></i>Buscar actualizaciones</button><button id="copy-system"><i class="ico copy"></i>Copiar info del sistema</button></div></section></div><div class="about-capabilities"><h3>Qué puedes hacer con ANILang</h3><div class="capability-grid"><div><b>Servidor local</b><span>Inicia y detén el servidor HTTP, abre el sitio y consulta su estado.</span></div><div><b>Proyectos</b><span>Organiza proyectos recientes y accede rápidamente a sus herramientas.</span></div><div><b>Plantillas</b><span>Crea una base para sitios web, APIs, arrays, funciones y clases.</span></div><div><b>Lenguaje y runtime</b><span>Prueba ejemplos, inspecciona logs y trabaja con el compilador nativo.</span></div></div></div></section>`;
}
function render(s: State) {
  document.documentElement.dataset.theme = settingsState.theme;
  app.innerHTML = `<div class="window-shell"><header class="titlebar" data-tauri-drag-region><img class="titlebar-logo-image" src="/assets/branding/anilang-icon.png" alt=""><strong>ANILang Control Center - v1.2.0</strong><span class="window-actions"><button id="minimize">−</button><button id="maximize">□</button><button id="close">×</button></span></header><header class="app-header"><img class="header-logo-image" src="/assets/branding/anilang-icon.png" alt=""><strong>ANILang Control Center</strong><span class="environment">Local Development Environment v1.2.0</span></header><main class="dashboard"><div id="ui-error" class="ui-error" hidden></div>${common(s)}<nav class="tabs">${tabs.map(([id, label]) => `<button data-tab="${id}" class="${tab === id ? "active" : ""}">${label}</button>`).join("")}</nav>${tab === "dashboard" ? dashboard(s) : tab === "projects" ? projects() : tab === "templates" ? templates() : tab === "examples" ? examples() : tab === "logs" ? logs(s) : tab === "settings" ? settings() : about()}</main><footer>Listo • Servidor ${s.status === "running" ? "ejecutándose" : "detenido"} en puerto 18080 • ANILang v1.2.4</footer></div>`;
  wire(s);
  if (tab === "examples") void populateRealExamples();
}
function showError(error: unknown) {
  const banner = document.querySelector<HTMLElement>("#ui-error");
  if (!banner) return;
  banner.hidden = false;
  banner.innerHTML = `<strong>Error:</strong> ${String(error)} <button aria-label="Cerrar error">×</button>`;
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
      const label = file.replace(/\.php$/, "").replace(/[-_]/g, " ");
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
    const run = document.querySelector<HTMLButtonElement>(".example-detail .view-heading button:last-child");
    if (run) run.dataset.example = file;
  } catch (error) {
    console.error("Could not read example", error);
  }
}
function wire(s: State) {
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
    if (!Number.isInteger(port) || port < 1 || port > 65535) return;
    try {
      await invoke("set_port", { port });
      settingsState = { ...settingsState, port };
      saveSettings(settingsState);
      await refresh();
    } catch (error) { showError(error); }
  });
  document.querySelector<HTMLButtonElement>("#save-settings")?.addEventListener("click", () => {
    settingsState = { theme: (document.querySelector<HTMLSelectElement>("#setting-theme")?.value || "system") as DesktopSettings["theme"], port: Number(document.querySelector<HTMLInputElement>("#setting-port")?.value || 18080), logLevel: document.querySelector<HTMLSelectElement>("#setting-level")?.value || "INFO", retention: document.querySelector<HTMLSelectElement>("#setting-retention")?.value || "30 días" };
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
    await navigator.clipboard?.writeText("ANILang Control Center v1.0.0\nANILang Engine v1.2.4\nRust + Tauri");
    (event.currentTarget as HTMLButtonElement).textContent = "✓ Información copiada";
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
        const run = document.querySelector<HTMLButtonElement>(
          ".example-detail .view-heading button:last-child",
        );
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
  document.querySelectorAll<HTMLButtonElement>(".filters button").forEach(
    (b) =>
      (b.onclick = () => {
        if (
          !["Limpiar", "Auto-scroll", "Exportar"].includes(
            b.textContent?.trim() || "",
          )
        ) {
          document
            .querySelectorAll(".filters button")
            .forEach((x) => x.classList.remove("selected"));
          b.classList.add("selected");
        }
      }),
  );
  const output = document.querySelector<HTMLElement>("#log-output");
  const originalLogs = output?.textContent || "";
  document
    .querySelector<HTMLInputElement>("#log-search")
    ?.addEventListener("input", (event) => {
      const query = (event.target as HTMLInputElement).value.toLowerCase();
      if (output)
        output.textContent = originalLogs
          .split("\n")
          .filter((line) => !query || line.toLowerCase().includes(query))
          .join("\n");
    });
  document
    .querySelector<HTMLButtonElement>("#clear-logs")
    ?.addEventListener("click", () => {
      if (output) output.textContent = "[INFO] Consola limpiada.";
    });
  document
    .querySelectorAll<HTMLButtonElement>(".filters button")
    .forEach((button) =>
      button.addEventListener("click", () => {
        const label = button.textContent?.split(" ")[0] || "Todos";
        if (!output || ["Limpiar", "Auto-scroll", "Exportar"].includes(label))
          return;
        output.textContent =
          label === "Todos"
            ? originalLogs
            : originalLogs
                .split("\n")
                .filter((line) => line.includes(`[${label.toUpperCase()}]`))
                .join("\n") || `[INFO] No hay eventos ${label}.`;
      }),
    );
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
    ?.addEventListener("click", () => {
      tab = "logs";
      render({
        ...s,
        message: `${s.message}\n[INFO] Plantilla seleccionada: ${document.querySelector<HTMLElement>(".template-card.selected")?.dataset.template || "Proyecto vacío"}\n[INFO] Preparado para crear un nuevo proyecto.`,
      });
    });
  document
    .querySelector<HTMLButtonElement>(
      ".example-detail .view-heading button:first-child",
    )
    ?.addEventListener("click", async () => {
      try {
        const button = document.querySelector<HTMLButtonElement>(
          ".example-detail .view-heading button:last-child",
        );
        const result = await invoke<ExampleResult>("run_example", {
          name: button?.dataset.example || "variables.php",
          checkOnly: true,
        });
        const output = document.querySelector<HTMLElement>("#example-output");
        if (output) output.textContent = `[CHECK] ${result.success ? "OK" : "FAILED"} · exit ${result.exit_code ?? "signal"} · ${result.duration_ms} ms\n${result.output}`;
      } catch (error) {
        console.error("Example check failed", error);
      }
    });
  document.querySelector<HTMLButtonElement>("#copy-example")?.addEventListener("click", async (event) => {
    const code = document.querySelector<HTMLElement>("#example-code")?.textContent || "";
    await navigator.clipboard?.writeText(code);
    (event.currentTarget as HTMLButtonElement).textContent = "✓ Copied";
    window.setTimeout(() => ((event.currentTarget as HTMLButtonElement).textContent = "▣ Copy"), 1200);
  });
  document.querySelector<HTMLButtonElement>("#open-example")?.addEventListener("click", async () => {
    const run = document.querySelector<HTMLButtonElement>(".example-detail .view-heading button:last-child");
    const name = run?.dataset.example || "variables.php";
    try { await invoke("open_example", { name }); } catch (error) { console.error("Could not open example", error); }
  });
  document
    .querySelector<HTMLButtonElement>(
      ".example-detail .view-heading button:last-child",
    )
    ?.addEventListener("click", async () => {
      try {
        const button = document.querySelector<HTMLButtonElement>(
          ".example-detail .view-heading button:last-child",
        );
        const result = await invoke<ExampleResult>("run_example", {
          name: button?.dataset.example || "variables.php",
          checkOnly: false,
        });
        const output = document.querySelector<HTMLElement>("#example-output");
        if (output) output.textContent = `[RUN] ${result.success ? "OK" : "FAILED"} · exit ${result.exit_code ?? "signal"} · ${result.duration_ms} ms\n${result.output}`;
      } catch (error) {
        console.error("Example run failed", error);
      }
    });
  document
    .querySelector<HTMLButtonElement>("#start")
    ?.addEventListener("click", async () => {
      try { await invoke("start_server"); await refresh(); } catch (error) { showError(error); }
    });
  document
    .querySelector<HTMLButtonElement>("#stop")
    ?.addEventListener("click", async () => {
      try { await invoke("stop_server"); await refresh(); } catch (error) { showError(error); }
    });
  document
    .querySelector<HTMLButtonElement>("#show-logs")
    ?.addEventListener("click", () => {
      tab = "logs";
      render(s);
    });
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
  render(await invoke<State>("runtime_state"));
}
refresh();
window.setInterval(() => {
  if (tab === "dashboard") void refresh();
}, 1000);

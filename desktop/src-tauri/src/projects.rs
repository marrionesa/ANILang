use std::{fs, path::PathBuf, process::Command, time::Instant};

fn anilang_executable() -> PathBuf {
    let name = if cfg!(target_os = "windows") { "anilang.exe" } else { "anilang" };
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for candidate in [
        manifest.join("../../../target/release").join(name),
        manifest.join("../../../target/debug").join(name),
    ] {
        if candidate.is_file() { return candidate; }
    }
    PathBuf::from(name)
}

#[derive(serde::Serialize)]
pub struct ProjectCheckResult {
    pub output: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub success: bool,
}

pub type ProjectRunResult = ProjectCheckResult;

#[derive(serde::Serialize)]
pub struct Project {
    path: PathBuf,
    root: PathBuf,
    manifest: bool,
}

fn template_files(template: &str) -> Result<Vec<(&'static str, &'static str)>, String> {
    let files = match template {
        "Proyecto vacío" => vec![("public/index.ani", "print \"Hola desde ANILang\";\n"), ("anilang.toml", "[project]\nname = \"ANILang project\"\nversion = \"0.1.0\"\n"), ("README.md", "# ANILang project\n\nPunto de entrada: `public/index.ani`.\n\nCreated with ANILang Control Center.\n")],
        "Hello World" => vec![("public/index.ani", "$saludo = \"Hola desde ANILang\";\n$version = \"0.1.0\";\nprint $saludo . \" · runtime \" . $version;\n"), ("README.md", "# Hello World\n\nEjemplo ANILang ejecutable con `anilang run public/index.ani`.\n")],
        "Sitio web" => vec![("public/index.ani", "$titulo = \"Sitio ANILang\";\n$secciones = [\"inicio\", \"lenguaje\", \"runtime\"];\nprint $titulo . \"\\nSecciones: \" . count($secciones);\n"), ("anilang.toml", "[project]\nname = \"website\"\nversion = \"0.1.0\"\n"), ("README.md", "# Sitio ANILang\n\nSitio escrito con variables y arrays de ANILang.\n")],
        "API HTTP" => vec![("src/routes.ani", "function respuesta($nombre) {\n    return \"Hola \" . $nombre;\n}\n"), ("public/index.ani", "function respuesta($nombre) {\n    return \"Hola \" . $nombre;\n}\n$nombre = $_GET[\"nombre\"] ?? \"ANILang\";\nprint respuesta($nombre);\n"), ("anilang.toml", "[project]\nname = \"api\"\nversion = \"0.1.0\"\n"), ("README.md", "# API ANILang\n\nEndpoint ejecutable con funciones, parámetros y query string.\n")],
        "Ejemplo con arrays" => vec![("examples/arrays.ani", "$items = [\"compiler\", \"vm\", \"server\"];\nprint count($items);\n"), ("README.md", "# Arrays ANILang\n")],
        "Ejemplo con funciones" => vec![("src/functions.ani", "function saludo($nombre) {\n    return \"Hola \" . $nombre;\n}\nprint saludo(\"ANILang\");\n"), ("README.md", "# Funciones ANILang\n")],
        "Ejemplo con clases" => vec![("src/classes.ani", "class Project {\n    public $name;\n    function __construct($name) { $this->name = $name; }\n    function label() { return \"Proyecto: \" . $this->name; }\n}\n$project = new Project(\"ANILang\");\nprint $project->label();\n"), ("README.md", "# Clases ANILang\n")],
        "Estructura recomendada" => vec![("public/index.ani", "function bienvenida($nombre) {\n    return \"Bienvenido, \" . $nombre;\n}\n$modulos = [\"compiler\", \"vm\", \"server\"];\nprint bienvenida(\"ANILang\") . \"\\nMódulos: \" . count($modulos);\n"), ("anilang.toml", "[project]\nname = \"anilang-project\"\nversion = \"0.1.0\"\n"), ("README.md", "# Proyecto ANILang\n\n- `public/index.ani`: entrada ejecutable.\n- `src/`: módulos ANILang.\n- `examples/`: ejemplos ejecutables.\n- `anilang.toml`: manifiesto del proyecto.\n")],
        _ => return Err("Plantilla no válida".into()),
    };
    Ok(files)
}

#[tauri::command]
pub fn create_project(
    template: String,
    name: String,
    destination: PathBuf,
) -> Result<Project, String> {
    let clean = name.trim();
    if clean.is_empty()
        || clean == "."
        || clean == ".."
        || clean.len() > 64
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(
            "El nombre solo puede contener letras, números, guiones y guiones bajos".into(),
        );
    }
    let destination = destination
        .canonicalize()
        .map_err(|e| format!("Destino inaccesible: {e}"))?;
    if !destination.is_dir() {
        return Err("El destino debe ser una carpeta".into());
    }
    let project_dir = destination.join(clean);
    if project_dir.exists() {
        return Err("Ya existe una carpeta con ese nombre".into());
    }
    let files = template_files(&template)?;
    for (relative, content) in files {
        let file = project_dir.join(relative);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(file, content).map_err(|e| e.to_string())?;
    }
    inspect_project(project_dir)
}

#[tauri::command]
pub fn inspect_project(path: PathBuf) -> Result<Project, String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("Proyecto inaccesible: {e}"))?;
    if !path.is_dir() {
        return Err("Selecciona un directorio".into());
    }
    let public = path.join("public");
    let root = if public.try_exists().map_err(|e| e.to_string())? {
        let resolved = public.canonicalize().map_err(|e| e.to_string())?;
        if !resolved.is_dir() || !resolved.starts_with(&path) {
            return Err("Directorio public no válido".into());
        }
        resolved
    } else {
        path.clone()
    };
    Ok(Project {
        manifest: path.join("anilang.toml").is_file(),
        path,
        root,
    })
}

#[tauri::command]
pub fn explore_project(path: PathBuf, terminal: bool) -> Result<(), String> {
    let project = inspect_project(path)?;
    #[cfg(target_os = "linux")]
    let mut command = if terminal {
        Command::new("x-terminal-emulator")
    } else {
        Command::new("xdg-open")
    };
    #[cfg(windows)]
    let mut command = if terminal {
        Command::new("wt.exe")
    } else {
        Command::new("explorer.exe")
    };
    if terminal {
        command.current_dir(&project.path);
        #[cfg(windows)]
        command.arg("-d").arg(&project.path);
    } else {
        command.arg(&project.path);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("No se pudo abrir el proyecto: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command]
pub fn check_project(path: PathBuf, executable: Option<String>) -> Result<ProjectCheckResult, String> {
    let project = inspect_project(path)?;
    let entry = project_entry(&project)?;
    let started = Instant::now();
    let executable = executable.filter(|path| PathBuf::from(path).is_file()).map(PathBuf::from).unwrap_or_else(anilang_executable);
    let output = Command::new(executable)
        .args(["check"])
        .arg(&entry)
        .output()
        .map_err(|error| format!("No se pudo ejecutar anilang check: {error}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(ProjectCheckResult {
        output: text,
        exit_code: output.status.code(),
        duration_ms: started.elapsed().as_millis(),
        success: output.status.success(),
    })
}

#[tauri::command]
pub fn run_project(path: PathBuf, executable: Option<String>) -> Result<ProjectRunResult, String> {
    let project = inspect_project(path)?;
    let entry = project_entry(&project)?;
    let started = Instant::now();
    let executable = executable.filter(|path| PathBuf::from(path).is_file()).map(PathBuf::from).unwrap_or_else(anilang_executable);
    let output = Command::new(executable)
        .args(["run"])
        .arg(&entry)
        .current_dir(&project.path)
        .output()
        .map_err(|error| format!("No se pudo ejecutar anilang run: {error}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(ProjectRunResult {
        output: text,
        exit_code: output.status.code(),
        duration_ms: started.elapsed().as_millis(),
        success: output.status.success(),
    })
}

fn project_entry(project: &Project) -> Result<PathBuf, String> {
    let preferred = project.root.join("index.ani");
    if preferred.is_file() { return Ok(preferred); }
    let preferred = project.root.join("index.php");
    if preferred.is_file() {
        return Ok(preferred);
    }
    let mut pending = vec![project.path.clone()];
    while let Some(directory) = pending.pop() {
        for entry in
            fs::read_dir(&directory).map_err(|e| format!("No se puede leer el proyecto: {e}"))?
        {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('.'))
            {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else if matches!(path.extension().and_then(|ext| ext.to_str()), Some("ani") | Some("php")) {
                return Ok(path);
            }
        }
    }
    Err("No se encontró ningún archivo ANILang o PHP ejecutable (.ani/.php) en el proyecto".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_destination() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock must be valid")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("anilang-desktop-project-{nonce}"));
        fs::create_dir_all(&path).expect("temporary destination must be created");
        path
    }

    #[test]
    fn every_template_generates_the_same_declared_files() {
        let templates = [
            "Proyecto vacío",
            "Hello World",
            "Sitio web",
            "API HTTP",
            "Ejemplo con arrays",
            "Ejemplo con funciones",
            "Ejemplo con clases",
            "Estructura recomendada",
        ];
        for template in templates {
            let destination = temporary_destination();
            let project = create_project(template.to_owned(), "demo".into(), destination.clone())
                .expect("template should generate");
            let expected = template_files(template).expect("template must exist");
            assert!(project.path.is_dir());
            for (relative, content) in expected {
                assert_eq!(
                    fs::read_to_string(project.path.join(relative)).unwrap(),
                    content
                );
            }
            fs::remove_dir_all(destination).expect("temporary project must be removed");
        }
    }

    #[test]
    fn invalid_names_and_existing_projects_are_rejected() {
        let destination = temporary_destination();
        assert!(create_project(
            "Hello World".into(),
            "../escape".into(),
            destination.clone()
        )
        .is_err());
        create_project("Hello World".into(), "demo".into(), destination.clone())
            .expect("first project");
        assert!(create_project("Hello World".into(), "demo".into(), destination.clone()).is_err());
        fs::remove_dir_all(destination).expect("temporary destination must be removed");
    }

    #[test]
    fn project_entry_prefers_public_index_and_falls_back_to_php() {
        let destination = temporary_destination();
        let project_root = destination.join("project");
        fs::create_dir_all(project_root.join("public")).unwrap();
        fs::write(project_root.join("public/index.ani"), "print \"ani\";").unwrap();
        fs::write(project_root.join("public/index.php"), "<?php echo 1;").unwrap();
        fs::write(project_root.join("other.php"), "<?php echo 2;").unwrap();
        let project = inspect_project(project_root.clone()).unwrap();
        assert_eq!(
            project_entry(&project).unwrap(),
            project.root.join("index.ani")
        );
        fs::remove_file(project.root.join("index.ani")).unwrap();
        assert_eq!(
            project_entry(&project).unwrap(),
            project.root.join("index.php")
        );
        fs::remove_file(project.root.join("index.php")).unwrap();
        assert_eq!(
            project_entry(&project).unwrap(),
            project.path.join("other.php")
        );
        fs::remove_dir_all(destination).unwrap();
    }

    #[test]
    fn project_entry_rejects_projects_without_php_files() {
        let destination = temporary_destination();
        fs::write(destination.join("README.md"), "project").unwrap();
        let project = inspect_project(destination.clone()).unwrap();
        let error = project_entry(&project).unwrap_err();
        assert!(error.contains("ningún archivo ANILang o PHP"));
        fs::remove_dir_all(destination).unwrap();
    }
}

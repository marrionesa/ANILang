use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageId {
    pub vendor: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageManifest {
    pub id: PackageId,
    pub version: SemVer,
    pub entry: String,
    pub dependencies: Vec<(PackageId, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutoloadMap {
    prefixes: Vec<(String, PathBuf)>,
}

impl AutoloadMap {
    pub fn add_psr4(&mut self, namespace: impl Into<String>, root: impl Into<PathBuf>) {
        self.prefixes.push((namespace.into(), root.into()));
    }

    pub fn resolve(&self, class_name: &str) -> Option<PathBuf> {
        self.prefixes
            .iter()
            .filter(|(prefix, _)| class_name.starts_with(prefix))
            .max_by_key(|(prefix, _)| prefix.len())
            .map(|(prefix, root)| {
                let relative = class_name[prefix.len()..].replace('\\', "/");
                root.join(format!("{relative}.php"))
            })
    }
}

impl PackageManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.entry.trim().is_empty() {
            return Err("package entry cannot be empty".into());
        }
        if !matches!(
            self.entry.rsplit_once('.').map(|(_, extension)| extension),
            Some("ani" | "php" | "anil")
        ) {
            return Err("package entry must use .ani or .php (legacy .anil is accepted)".into());
        }
        for (package, requirement) in &self.dependencies {
            if package.vendor.is_empty() || package.name.is_empty() || requirement.is_empty() {
                return Err("package dependency is incomplete".into());
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<String, String> {
        self.validate()?;
        let dependencies = self
            .dependencies
            .iter()
            .map(|(id, requirement)| format!("{}/{}={requirement}", id.vendor, id.name))
            .collect::<Vec<_>>();
        Ok(format!(
            "name={}/{}\nversion={}.{}.{}\nentry={}\ndependencies={}\n",
            self.id.vendor,
            self.id.name,
            self.version.major,
            self.version.minor,
            self.version.patch,
            self.entry,
            dependencies.join(";")
        ))
    }

    pub fn decode(input: &str) -> Result<Self, String> {
        let mut fields = HashMap::new();
        for line in input.lines() {
            let (key, value) = line.split_once('=').ok_or("invalid manifest line")?;
            fields.insert(key, value);
        }
        let id = PackageId::parse(fields.get("name").ok_or("manifest name missing")?)?;
        let version = SemVer::parse(fields.get("version").ok_or("manifest version missing")?)?;
        let entry = fields
            .get("entry")
            .ok_or("manifest entry missing")?
            .to_string();
        let dependencies = fields
            .get("dependencies")
            .unwrap_or(&"")
            .split(';')
            .filter(|value| !value.is_empty())
            .map(|value| {
                let (package, requirement) = value.split_once('=').ok_or("invalid dependency")?;
                Ok((PackageId::parse(package)?, requirement.to_string()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let manifest = Self {
            id,
            version,
            entry,
            dependencies,
        };
        manifest.validate()?;
        Ok(manifest)
    }
}

impl SemVer {
    pub fn parse(value: &str) -> Result<Self, String> {
        let value = value.strip_prefix('v').unwrap_or(value);
        let parts: Vec<_> = value.split('.').collect();
        if parts.len() != 3 {
            return Err("version must use major.minor.patch".into());
        }
        let parse = |part: &str| {
            part.parse::<u64>()
                .map_err(|_| "invalid semantic version".to_owned())
        };
        Ok(Self {
            major: parse(parts[0])?,
            minor: parse(parts[1])?,
            patch: parse(parts[2])?,
        })
    }

    pub fn satisfies(self, requirement: &str) -> Result<bool, String> {
        if let Some(version) = requirement.strip_prefix('^') {
            let base = Self::parse(version)?;
            return Ok(self >= base && self.major == base.major);
        }
        if let Some((minimum, maximum)) = requirement.split_once(',') {
            let minimum = Self::parse(minimum.strip_prefix(">=").ok_or("invalid minimum")?)?;
            let maximum = Self::parse(maximum.strip_prefix('<').ok_or("invalid maximum")?)?;
            return Ok(self >= minimum && self < maximum);
        }
        Ok(self == Self::parse(requirement)?)
    }
}

impl PackageId {
    pub fn parse(value: &str) -> Result<Self, String> {
        let (vendor, name) = value
            .split_once('/')
            .ok_or("package id must be vendor/name")?;
        if vendor.is_empty() || name.is_empty() || name.contains('/') {
            return Err("package id must contain one non-empty vendor/name pair".into());
        }
        Ok(Self {
            vendor: vendor.into(),
            name: name.into(),
        })
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Debug, Clone)]
pub struct LocalCache {
    root: PathBuf,
}

#[derive(Debug, Default)]
pub struct DependencyGraph {
    edges: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockEntry {
    pub package: String,
    pub version: String,
    pub source: String,
    pub checksum: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Lockfile {
    pub entries: Vec<LockEntry>,
}

impl Lockfile {
    pub fn upsert(&mut self, entry: LockEntry) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|existing| existing.package == entry.package)
        {
            *existing = entry;
        } else {
            self.entries.push(entry);
        }
    }

    pub fn encode(&self) -> String {
        let mut entries = self.entries.clone();
        entries.sort_by(|left, right| left.package.cmp(&right.package));
        entries
            .into_iter()
            .map(|entry| {
                format!(
                    "{}\t{}\t{}\t{}\n",
                    entry.package, entry.version, entry.source, entry.checksum
                )
            })
            .collect()
    }

    pub fn decode(input: &str) -> Result<Self, String> {
        let mut entries = Vec::new();
        for (line_number, line) in input.lines().enumerate() {
            let fields: Vec<_> = line.split('\t').collect();
            if fields.len() != 4 || fields.iter().any(|field| field.is_empty()) {
                return Err(format!(
                    "invalid lockfile entry at line {}",
                    line_number + 1
                ));
            }
            if fields[3].len() != 64 || !fields[3].bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(format!("invalid checksum at line {}", line_number + 1));
            }
            entries.push(LockEntry {
                package: fields[0].into(),
                version: fields[1].into(),
                source: fields[2].into(),
                checksum: fields[3].into(),
            });
        }
        Ok(Self { entries })
    }
}

impl DependencyGraph {
    pub fn add_package(&mut self, package: impl Into<String>, dependencies: Vec<String>) {
        self.edges.insert(package.into(), dependencies);
    }

    pub fn resolve(&self) -> Result<Vec<String>, String> {
        fn visit(
            node: &str,
            graph: &HashMap<String, Vec<String>>,
            visiting: &mut HashSet<String>,
            visited: &mut HashSet<String>,
            output: &mut Vec<String>,
        ) -> Result<(), String> {
            if visited.contains(node) {
                return Ok(());
            }
            if !visiting.insert(node.to_owned()) {
                return Err(format!("dependency cycle detected at {node}"));
            }
            let mut dependencies = graph.get(node).cloned().unwrap_or_default();
            dependencies.sort();
            for dependency in dependencies {
                visit(&dependency, graph, visiting, visited, output)?;
            }
            visiting.remove(node);
            visited.insert(node.to_owned());
            output.push(node.to_owned());
            Ok(())
        }

        let mut nodes: Vec<_> = self.edges.keys().cloned().collect();
        nodes.sort();
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        let mut output = Vec::new();
        for node in nodes {
            visit(&node, &self.edges, &mut visiting, &mut visited, &mut output)?;
        }
        Ok(output)
    }
}

impl LocalCache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn put(&self, bytes: &[u8]) -> Result<String, String> {
        let checksum = sha256_hex(bytes);
        fs::create_dir_all(&self.root).map_err(|error| error.to_string())?;
        let destination = self.path_for(&checksum);
        if !destination.exists() {
            let temporary = destination.with_extension("tmp");
            fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
            fs::rename(temporary, &destination).map_err(|error| error.to_string())?;
        }
        Ok(checksum)
    }

    pub fn get(&self, checksum: &str) -> Result<Option<Vec<u8>>, String> {
        if checksum.len() != 64 || !checksum.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("invalid package checksum".into());
        }
        let path = self.path_for(checksum);
        if !path.exists() {
            return Ok(None);
        }
        fs::read(path).map(Some).map_err(|error| error.to_string())
    }

    pub fn get_verified(&self, checksum: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(bytes) = self.get(checksum)? else {
            return Ok(None);
        };
        if sha256_hex(&bytes) != checksum.to_ascii_lowercase() {
            return Err("cached package checksum mismatch".into());
        }
        Ok(Some(bytes))
    }

    pub fn install_verified(
        &self,
        checksum: &str,
        destination: impl AsRef<std::path::Path>,
    ) -> Result<bool, String> {
        let Some(bytes) = self.get_verified(checksum)? else {
            return Ok(false);
        };
        let destination = destination.as_ref();
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(destination, bytes).map_err(|error| error.to_string())?;
        Ok(true)
    }

    fn path_for(&self, checksum: &str) -> PathBuf {
        self.root.join(checksum)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AutoloadMap, DependencyGraph, LocalCache, LockEntry, Lockfile, PackageId, PackageManifest,
        SemVer, sha256_hex,
    };

    #[test]
    fn package_identity_requires_vendor_and_name() {
        assert_eq!(PackageId::parse("anilang/core").unwrap().vendor, "anilang");
        assert!(PackageId::parse("core").is_err());
    }

    #[test]
    fn psr4_autoload_map_resolves_longest_namespace_prefix() {
        let mut map = AutoloadMap::default();
        map.add_psr4("App\\", "src");
        map.add_psr4("App\\Domain\\", "domain");
        assert_eq!(
            map.resolve("App\\Domain\\User"),
            Some("domain/User.php".into())
        );
    }

    #[test]
    fn semver_restrictions_are_checked() {
        let version = SemVer::parse("1.4.2").unwrap();
        assert!(version.satisfies("^1.2.0").unwrap());
        assert!(version.satisfies(">=1.0.0,<2.0.0").unwrap());
        assert!(!version.satisfies("^2.0.0").unwrap());
    }

    #[test]
    fn package_manifest_validates_entry_and_dependencies() {
        let manifest = PackageManifest {
            id: PackageId::parse("anilang/app").unwrap(),
            version: SemVer::parse("0.1.0").unwrap(),
            entry: "src/main.ani".into(),
            dependencies: vec![(
                PackageId::parse("anilang/core").unwrap(),
                ">=1.0.0,<2.0.0".into(),
            )],
        };
        assert!(manifest.validate().is_ok());
        assert_eq!(
            PackageManifest::decode(&manifest.encode().unwrap()).unwrap(),
            manifest
        );
    }

    #[test]
    fn package_manifest_accepts_php_and_legacy_anil_entries() {
        for entry in ["src/main.php", "src/main.anil"] {
            let manifest = PackageManifest {
                id: PackageId::parse("anilang/app").unwrap(),
                version: SemVer::parse("0.1.0").unwrap(),
                entry: entry.into(),
                dependencies: Vec::new(),
            };
            assert!(manifest.validate().is_ok(), "entry: {entry}");
        }
    }

    #[test]
    fn package_manifest_rejects_unknown_entry_extensions() {
        let manifest = PackageManifest {
            id: PackageId::parse("anilang/app").unwrap(),
            version: SemVer::parse("0.1.0").unwrap(),
            entry: "src/main.txt".into(),
            dependencies: Vec::new(),
        };
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn checksum_is_stable_sha256_hex() {
        assert_eq!(
            sha256_hex(b"anilang"),
            "0ff85b6841e2feb7b4b240714c675134373c2554cd68d7e7ff871579a304c0c9"
        );
    }

    #[test]
    fn local_cache_round_trips_by_checksum() {
        let root =
            std::env::temp_dir().join(format!("anilang-package-cache-{}", std::process::id()));
        let cache = LocalCache::new(&root);
        let checksum = cache.put(b"package-bytes").unwrap();
        assert_eq!(
            cache.get(&checksum).unwrap(),
            Some(b"package-bytes".to_vec())
        );
        assert!(cache.get("not-a-checksum").is_err());
        assert_eq!(
            cache.get_verified(&checksum).unwrap(),
            Some(b"package-bytes".to_vec())
        );
        let destination = root.join("installed/package.bin");
        assert!(cache.install_verified(&checksum, &destination).unwrap());
        assert_eq!(std::fs::read(destination).unwrap(), b"package-bytes");
        std::fs::write(root.join(&checksum), b"tampered").unwrap();
        assert!(cache.get_verified(&checksum).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn dependency_graph_is_deterministic_and_rejects_cycles() {
        let mut graph = DependencyGraph::default();
        graph.add_package("app", vec!["core".into(), "util".into()]);
        graph.add_package("core", vec![]);
        graph.add_package("util", vec!["core".into()]);
        assert_eq!(graph.resolve().unwrap(), vec!["core", "util", "app"]);
        graph.add_package("core", vec!["app".into()]);
        assert!(graph.resolve().is_err());
    }

    #[test]
    fn lockfile_round_trip_is_deterministic() {
        let lockfile = Lockfile {
            entries: vec![LockEntry {
                package: "anilang/core".into(),
                version: "1.2.3".into(),
                source: "local".into(),
                checksum: "0ff85b6841e2feb7b4b240714c675134373c2554cd68d7e7ff871579a304c0c9".into(),
            }],
        };
        assert_eq!(Lockfile::decode(&lockfile.encode()).unwrap(), lockfile);
        assert!(Lockfile::decode("broken").is_err());
        let mut updated = lockfile.clone();
        updated.upsert(LockEntry {
            package: "anilang/core".into(),
            version: "1.3.0".into(),
            source: "local".into(),
            checksum: "abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcd".into(),
        });
        assert_eq!(updated.entries.len(), 1);
        assert_eq!(updated.entries[0].version, "1.3.0");
    }
}

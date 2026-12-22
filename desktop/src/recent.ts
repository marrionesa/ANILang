export type Project = { path: string; root: string; manifest: boolean };
type Recent = Project & { used: number };
const key = "anilang.recent.v1";
const lastKey = "anilang.last-project.v1";

export function recent(storage: Storage): Recent[] {
  try {
    const data = JSON.parse(storage.getItem(key) || "[]");
    return data.filter((p: Recent) => p && typeof p.path === "string" && p.path &&
      typeof p.root === "string" && typeof p.manifest === "boolean" && Number.isFinite(p.used));
  } catch { return []; }
}

export function remember(storage: Storage, project: Project, remove = false) {
  const others = recent(storage).filter(item => item.path !== project.path);
  if (!remove) {
    others.unshift({ ...project, used: Date.now() });
    storage.setItem(lastKey, JSON.stringify(project));
  } else if (last(storage)?.path === project.path) {
    storage.removeItem(lastKey);
  }
  storage.setItem(key, JSON.stringify(others));
}

export function last(storage: Storage): Project | null {
  try {
    const project = JSON.parse(storage.getItem(lastKey) || "null") as Project | null;
    return project && typeof project.path === "string" && typeof project.root === "string" && typeof project.manifest === "boolean"
      ? project : null;
  } catch { return null; }
}

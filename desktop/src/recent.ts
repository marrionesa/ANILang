export type Project = { path: string; root: string; manifest: boolean };
export type Recent = Project & { used: number; pinned: boolean };
const key = "anilang.recent.v1";
const lastKey = "anilang.last-project.v1";

export function recent(storage: Storage): Recent[] {
  try {
    const data = JSON.parse(storage.getItem(key) || "[]");
    return sortRecent(data.filter((p: Recent) => p && typeof p.path === "string" && p.path &&
      typeof p.root === "string" && typeof p.manifest === "boolean" && Number.isFinite(p.used))
      .map((p: Recent) => ({ ...p, pinned: p.pinned === true })));
  } catch { return []; }
}

function sortRecent(items: Recent[]): Recent[] {
  return items.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.used - a.used);
}

export function remember(storage: Storage, project: Project, remove = false) {
  const previous = recent(storage).find(item => item.path === project.path);
  const others = recent(storage).filter(item => item.path !== project.path);
  if (!remove) {
    others.unshift({ ...project, used: Date.now(), pinned: previous?.pinned === true });
    storage.setItem(lastKey, JSON.stringify(project));
  } else if (last(storage)?.path === project.path) {
    storage.removeItem(lastKey);
  }
  storage.setItem(key, JSON.stringify(sortRecent(others)));
}

export function togglePinned(storage: Storage, path: string): boolean {
  const items = recent(storage);
  const item = items.find(project => project.path === path);
  if (!item) return false;
  item.pinned = !item.pinned;
  storage.setItem(key, JSON.stringify(sortRecent(items)));
  return item.pinned;
}

export function last(storage: Storage): Project | null {
  try {
    const project = JSON.parse(storage.getItem(lastKey) || "null") as Project | null;
    return project && typeof project.path === "string" && typeof project.root === "string" && typeof project.manifest === "boolean"
      ? project : null;
  } catch { return null; }
}

import test from "node:test";
import assert from "node:assert/strict";
import { last, recent, remember, togglePinned } from "../src/recent.ts";

const data = new Map();
const storage = () => ({ getItem: k => data.get(k), setItem: (k,v) => data.set(k,v), removeItem: k => data.delete(k) });

test("reload, deduplicate, reorder and remove without losing other projects", () => {
  data.clear();
  const a = { path: "/a", root: "/a/public", manifest: true };
  const b = { path: "/b", root: "/b", manifest: false };
  for (const project of [a,b,a]) remember(storage(), project);
  assert.deepEqual(recent(storage()).map(p => p.root), [a.root,b.root]);
  remember(storage(), a, true);
  assert.deepEqual(recent(storage()).map(p => p.path), [b.path]);
});

test("remembers and clears the last project profile", () => {
  const store = storage();
  const project = { path: "/tmp/app", root: "/tmp/app", manifest: true };
  remember(store, project);
  assert.deepEqual(last(store), project);
  remember(store, project, true);
  assert.equal(last(store), null);
});

test("invalid saved data cannot break startup", () => {
  for (const value of ["{", "null", "[null,{}]"])
    assert.deepEqual(recent({ getItem: () => value }), []);
});

test("pins survive reuse and pinned projects sort first", () => {
  data.clear();
  const store = storage();
  const a = { path: "/a", root: "/a", manifest: false };
  const b = { path: "/b", root: "/b", manifest: false };
  remember(store, a);
  remember(store, b);
  assert.equal(togglePinned(store, "/a"), true);
  assert.deepEqual(recent(store).map(p => p.path), ["/a", "/b"]);
  remember(store, a);
  assert.equal(recent(store)[0].pinned, true);
  assert.equal(togglePinned(store, "/a"), false);
});

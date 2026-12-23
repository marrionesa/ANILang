import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const source = await readFile(new URL("../src/main.ts", import.meta.url), "utf8");

for (const tab of ["dashboard", "projects", "templates", "examples", "logs", "settings", "about"]) {
  assert.match(source, new RegExp(`\\[\\"${tab}\\"`), `missing ${tab} tab`);
}

assert.match(source, /querySelectorAll<HTMLButtonElement>\("\[data-tab\]"\)/);
assert.match(source, /id="open-docs"/);
assert.match(source, /id="open-repository"/);
assert.match(source, /querySelector<HTMLButtonElement>\("#open-docs"\)/);
assert.match(source, /querySelector<HTMLButtonElement>\("#open-repository"\)/);

for (const control of [
  "log-search",
  "origin",
  "clear-logs",
  "auto",
  "copy-log",
  "export-log",
]) {
  assert.match(source, new RegExp(`id=\\"${control}\\"`), `missing log control ${control}`);
}
assert.match(source, /querySelectorAll<HTMLButtonElement>\("\[data-level\]"\)/);
assert.match(source, /navigator\.clipboard\.writeText\(output\.textContent/);
assert.match(source, /download = "anilang\.log"/);
assert.match(source, /updateLogs\(true\)/);

console.log("Desktop UI source checks passed");

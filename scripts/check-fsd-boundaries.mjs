import { readdirSync, readFileSync } from "node:fs";
import { relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const source = fileURLToPath(new URL("../src", import.meta.url));
const layers = ["app", "pages", "widgets", "features", "entities", "shared"];
const errors = [];
let files = 0;

function slice(parts) {
  if (parts[0] === "features" && parts[1] === "workbench") return parts[2];
  if (parts[0] === "features" || parts[0] === "widgets") return parts[1];
}

for (const entry of readdirSync(source, { recursive: true, withFileTypes: true })) {
  const path = resolve(entry.parentPath, entry.name);
  const file = relative(source, path);
  const from = file.split(sep);
  if (file === "AGENTS.md" || file === "main.rs") continue;
  if (!layers.includes(from[0]) || (entry.isFile() && !file.endsWith(".rs"))) {
    errors.push("src/" + file + " is outside the native UI layers");
    continue;
  }
  if (!entry.isFile()) continue;
  files++;
  const code = readFileSync(path, "utf8");
  for (const match of code.matchAll(/\bcrate::(\{|\w+(?:::\w+)*)/g)) {
    const to = match[1].split("::");
    const where = "src/" + file + ":" + code.slice(0, match.index).split("\n").length;
    if (to[0] === "{") {
      errors.push(where + " import each crate layer separately");
    } else if (layers.indexOf(to[0]) < layers.indexOf(from[0])) {
      errors.push(where + " import points up to " + to[0]);
    } else if (to[0] === from[0] && slice(from) && slice(to) !== slice(from)) {
      errors.push(where + " import crosses slices in " + from[0]);
    }
  }
}
if (errors.length || !files) {
  console.error(errors.join("\n") || "No Rust frontend modules found.");
  process.exitCode = 1;
} else {
  console.log("Checked native UI dependencies in " + files + " Rust modules.");
}

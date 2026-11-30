import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { parseSync, Visitor } from "vite";

const sourceRoot = fileURLToPath(new URL("../src", import.meta.url));
const layers = ["app", "pages", "widgets", "features", "entities", "shared"];
const slicedLayers = new Set(["pages", "widgets", "features", "entities"]);
const errors = [];

function sliceEntry(path) {
  const [layer, slice] = path;
  if (!slicedLayers.has(layer)) return null;
  return path.slice(0, layer === "features" && slice === "workbench" ? 3 : 2).join("/");
}

function checkImport(filePath, source, specifier) {
  if (specifier.startsWith(".")) {
    const target = relative(sourceRoot, resolve(dirname(filePath), specifier));
    if (source[0] === "shared" && source[1] === "config" && target.startsWith(".." + sep)) {
      return;
    }
    return "Use @/ for frontend imports";
  }
  if (!specifier.startsWith("@/")) return;

  const target = specifier.slice(2).split("/");
  const fromLayer = layers.indexOf(source[0]);
  const toLayer = layers.indexOf(target[0]);
  if (toLayer === -1 || target.includes("..")) return "Import must resolve to a FSD layer";
  if (toLayer < fromLayer) return "Import points to a higher FSD layer";
  if (toLayer === fromLayer && slicedLayers.has(source[0]) && source[1] !== target[1]) {
    return "Import crosses slices in the same FSD layer";
  }

  const entry = sliceEntry(target);
  if (entry !== null && entry !== sliceEntry(source) &&
    (target.join("/") !== entry || !existsSync(resolve(sourceRoot, entry, "index.ts")))) {
    return "Import through the slice's index.ts";
  }
}

for (const entry of readdirSync(sourceRoot, { withFileTypes: true })) {
  const unknownLayer = entry.isDirectory() && !layers.includes(entry.name);
  const ungroupedSource = entry.isFile() && /\.(tsx?|css)$/.test(entry.name) && !entry.name.endsWith(".d.ts");
  if (unknownLayer || ungroupedSource) {
    errors.push("src/" + entry.name + " is outside the FSD layers");
  }
}

for (const entry of readdirSync(sourceRoot, { recursive: true, withFileTypes: true })) {
  if (!entry.isFile() || !/\.tsx?$/.test(entry.name)) continue;
  const path = resolve(entry.parentPath, entry.name);
  const source = relative(sourceRoot, path).split(sep);
  if (!layers.includes(source[0])) continue;
  const text = readFileSync(path, "utf8");
  const { program, errors: syntaxErrors } = parseSync(path, text);
  for (const error of syntaxErrors) {
    errors.push("src/" + source.join("/") + " " + error.message);
  }

  function inspect({ source: specifier }) {
    const value = specifier?.type === "TemplateLiteral" && specifier.expressions.length === 0
      ? specifier.quasis[0].value.cooked
      : specifier?.value;
    if (typeof value !== "string") return;
    const problem = checkImport(path, source, value);
    if (problem) {
      const line = text.slice(0, specifier.start).split("\n").length;
      errors.push("src/" + source.join("/") + ":" + line + " " + problem + " (" + value + ")");
    }
  }
  new Visitor({
    ImportDeclaration: inspect,
    ExportNamedDeclaration: inspect,
    ExportAllDeclaration: inspect,
    ImportExpression: inspect,
    TSImportType: inspect,
    TSExternalModuleReference: ({ expression }) => inspect({ source: expression }),
  }).visit(program);
}

if (errors.length > 0) {
  console.error(errors.join("\n"));
  process.exitCode = 1;
} else {
  console.log("FSD boundaries passed.");
}

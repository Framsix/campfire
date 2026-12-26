const fs = require("node:fs"),
  path = require("node:path"),
  os = require("node:os");
const registry = path.join(
  process.env.CARGO_HOME || path.join(os.homedir(), ".cargo"),
  "registry",
  "src",
);
const sources = fs.readdirSync(registry).map((d) => path.join(registry, d));
const groups = new Map();
function collect(name, folder) {
  if (!folder || !fs.existsSync(folder)) return;
  for (const file of fs.readdirSync(folder)) {
    if (!/^(LICENSE|COPYING|NOTICE|UNLICENSE)([-._].*)?$/i.test(file)) continue;
    const source = path.join(folder, file);
    if (!fs.statSync(source).isFile()) continue;
    const text = fs.readFileSync(source, "utf8").replace(/\r\n/g, "\n").trim();
    if (!groups.has(text)) groups.set(text, []);
    groups.get(text).push(name + "/" + file);
  }
}
const lock = fs.readFileSync("Cargo.lock", "utf8");
for (const [, name, version] of lock.matchAll(
  /^name = "([^"]+)"\r?\nversion = "([^"]+)"/gm,
)) {
  const id = name + "-" + version;
  collect(
    id,
    sources.map((d) => path.join(d, id)).find((d) => fs.existsSync(d)),
  );
}
for (const [folder, pkg] of Object.entries(
  require("../package-lock.json").packages,
)) {
  if (!folder || pkg.dev) continue;
  collect(folder.replace(/^node_modules\//, "") + "-" + pkg.version, folder);
}
if (groups.size < 10) throw Error("Missing source or JS dependencies");
fs.writeFileSync(
  process.argv[2],
  fs.readFileSync("ui/OFL-Golos.txt", "utf8") +
    "\n" +
    [...groups.entries()]
      .map(([text, list]) => list.join(", ") + "\n\n" + text)
      .join("\n\n") +
    "\n",
);

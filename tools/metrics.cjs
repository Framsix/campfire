const fs = require("node:fs");
const { execFileSync } = require("node:child_process");
const path = require("node:path");
const dir = fs.mkdtempSync(
  path.join(require("node:os").tmpdir(), "campfire-jvm-"),
);
try {
  const run = (cmd, ...args) =>
    execFileSync(cmd, args, { stdio: "inherit", windowsHide: true });
  run(
    "javac",
    "--release",
    "8",
    "-encoding",
    "UTF-8",
    "-d",
    dir,
    "tools/CampfireMetrics.java",
  );
  const manifest = path.join(dir, "manifest.txt");
  fs.writeFileSync(manifest, "Premain-Class: CampfireMetrics\n\n");
  run(
    "jar",
    "cfm",
    "dist/metrics.jar",
    manifest,
    "-C",
    dir,
    "CampfireMetrics.class",
  );
} finally {
  for (const f of ["manifest.txt", "CampfireMetrics.class"])
    fs.rmSync(path.join(dir, f), { force: true });
  fs.rmdirSync(dir);
}

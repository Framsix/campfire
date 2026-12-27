const fs = require("node:fs"),
  path = require("node:path"),
  { spawn } = require("node:child_process"),
  assert = require("node:assert/strict");
const dir = fs.mkdtempSync(path.resolve(process.env.TEMP_K2, "smoke-"));
const write = (p, x) => {
  const f = path.join(dir, p);
  fs.mkdirSync(path.dirname(f), { recursive: true });
  fs.writeFileSync(f, x);
};
const read = (p) => fs.readFileSync(path.join(dir, p), "utf8");
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
let b, child, api, url, token;
async function wait(f) {
  for (let i = 0; i < 80; i++) {
    if (await f()) return;
    await pause(180);
  }
  throw Error("timeout " + f.toString().slice(0, 100));
}
async function start(client = false) {
  let exe = path.join(
    dir,
    process.platform === "win32"
      ? client
        ? "Campfire-PC.exe"
        : "Campfire.exe"
      : "campfire",
  );
  fs.copyFileSync(process.env.KOSTER_BUILD, exe);
  child = spawn(exe, ["--headless"], { windowsHide: true, cwd: dir });
  const link = "data/v2/" + (client ? "pc" : "host") + ".url.txt";
  await wait(() => {
    if (child.exitCode !== null)
      throw Error(
        "exit " +
          child.exitCode +
          " " +
          (fs.existsSync(path.join(dir, "data/v2/start-error.txt"))
            ? read("data/v2/start-error.txt")
            : "no log"),
      );
    return fs.existsSync(path.join(dir, link));
  });
  url = read(link);
  token = url.split("#")[1];
  api = async (op, args = {}) => {
    let origin = new URL(url).origin;
    const r = await fetch(origin + "/api", {
      method: "POST",
      headers: {
        Origin: origin,
        Authorization: "Bearer " + token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ op, id: "cte2", ...args }),
    });
    let j = await r.json();
    if (j.error) throw Error(j.error);
    return j.ok;
  };
}
async function run() {
  const w = (p, x) => write("servers/cte2/" + p, x);
  w("server.jar", fs.readFileSync("tests/fixture.jar"));
  const install = process.env.CAMPFIRE_DOWNLOAD_TEST === "1";
  if (install) w("variables.txt", "MINECRAFT_VERSION=1.20.1\n");
  w("world/level.dat", "example data");
  w("eula.txt", "eula=true");
  w(
    "server.properties",
    "server-ip=127.0.0.1\nonline-mode=false\nserver-port=35868\nwhite-list=true\n",
  );
  w("mods/servercore-forge-1.5.2+1.20.1.jar", "");
  w(
    "config/servercore/config.yml",
    "  - category: 'MONSTER'\n    mobcap: 70\n    spawn-interval: 1\n",
  );
  write(
    "data/v2/network.json",
    JSON.stringify({ tail: false, manage: false, game: false }),
  );
  write(
    "data/cte2.json",
    JSON.stringify({ xms: 1, xmx: 2, keep: 10, preventSleep: false }),
  );
  write("servers/Other/server.properties", "");
  const settings = {
    channel: "beta",
    check: false,
    download: true,
    automatic: false,
  };
  for (const tag of ["pc", "server"])
    write(
      "data/v2/updates-" + tag + "/settings.json",
      JSON.stringify(settings),
    );
  await start();
  let state = () => api("state");
  assert.equal((await state()).pack.cfg.keep, 3);
  assert.equal(
    (
      await fetch(new URL(url).origin + "/api", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      })
    ).status,
    403,
  );
  await api("select", { id: "Other" });
  await api("select");
  console.log("Auth & profiles OK");
  if (process.env.CAMPFIRE_API_TEST === "1") {
    assert.equal(
      (await state()).os,
      process.platform === "darwin" ? "macos" : "linux",
    );
    assert.equal((await state()).pack.targetJava, 17);
    await api("start");
    for (let i = 0; i < 180; i++) {
      const current = await state();
      if (current.error) throw Error(current.error);
      if (current.status === "online") break;
      await pause(1000);
    }
    const active = await state();
    assert.equal(active.status, "online");
    assert.ok(active.pack.java.includes("temurin-17"));
    await wait(async () => (await state()).metric.heapUsed > 0);
    assert.deepEqual(active.listeners, []);
    await api("cmd", { cmd: "list" });
    await api("stop");
    await wait(async () => {
      const s = await state();
      return !s.pid && !s.busy && s.pack.copies.length === 1;
    });
    await api("quit");
    await wait(() => child.exitCode !== null);
    assert.equal(child.exitCode, 0);
    console.log("Temurin auto-install, Java fixture, shutdown and backup OK");
    return;
  }
  const pw = require("playwright-core");
  b = await pw.chromium.launch({
    executablePath: process.env.CHROME,
    headless: true,
    args: [
      "--disable-background-networking",
      "--disable-sync",
      "--no-first-run",
    ],
  });
  const page = await b.newPage({ viewport: { width: 1366, height: 840 } });
  page.setDefaultTimeout(7500);
  page.on("pageerror", (err) => {
    console.error(err.message);
    process.exitCode = 1;
  });
  await page.goto(url);
  await page.locator("header").waitFor();
  const nav = async (i) => {
    await page.locator("nav button").nth(i).click();
  };
  const shot = async (n) => {
    await page.waitForTimeout(330);
    await page.screenshot({ path: path.join(process.env.TEMP_K2, n + ".png") });
  };
  await shot("home");
  await nav(10);
  const channel = page.getByLabel("Сервер · Канал обновлений");
  await channel.selectOption("stable");
  await wait(
    async () => (await state()).updates.state.settings.channel === "stable",
  );
  await wait(async () => (await channel.inputValue()) === "stable");
  await shot("updates");
  await channel.selectOption("beta");
  await wait(
    async () => (await state()).updates.state.settings.channel === "beta",
  );
  await nav(0);
  await page
    .locator(".banner [role=status]", { hasText: "Остановлен" })
    .waitFor();
  await nav(8);
  await page.getByText("Как добавить сборку").waitFor();
  await shot("profiles");
  await nav(9);
  await page.getByLabel("Версия Java").selectOption("temurin-25");
  await page.getByRole("button", { name: "Установить Java 25" }).waitFor();
  await shot("java");
  await page.getByLabel("Версия Java").selectOption("auto");
  await page.getByText("Сохранить", { exact: true }).click();
  await page.getByText("Параметры сохранены").waitFor();
  await nav(3);
  await page.getByLabel("Белый список Minecraft").uncheck();
  await page.getByText("Сохранить", { exact: true }).click();
  await wait(() =>
    read("servers/cte2/server.properties").includes("white-list=false"),
  );
  assert.ok(
    read("servers/cte2/server.properties").includes("online-mode=false"),
  );
  await page.getByText("Параметры сохранены").waitFor();
  await nav(4);
  await shot("mods");
  console.log("SC", (await state()).pack.plugins.sc);
  await page.getByLabel("Лимит монстров").fill("90");
  await page.getByText("Сохранить", { exact: true }).click();
  await wait(() =>
    read("servers/cte2/config/servercore/config.yml").includes("mobcap: 90"),
  );
  await page.getByText("ServerCore сохранён").waitFor();
  w("config/demo/options.json", '{"cap":70}\r\n');
  await page.getByText("Файлы конфигурации", { exact: true }).click();
  await page.getByText("config/demo/options.json", { exact: true }).click();
  const editor = page.getByLabel("Содержимое конфига");
  await editor.fill('{"cap":90}\n');
  await page.getByText("Сохранить файл", { exact: true }).click();
  await page.getByText("Файл сохранён", { exact: true }).waitFor();
  assert.equal(read("servers/cte2/config/demo/options.json"), '{"cap":90}\r\n');
  await shot("config");
  page.once("dialog", (d) => d.accept());
  await page.getByText("Вернуть предыдущий").click();
  await page.getByText("Предыдущая версия восстановлена").waitFor();
  const config = "config/demo/options.json";
  assert.equal(read("servers/cte2/" + config), '{"cap":70}\r\n');
  const rev = (await api("fileRead", { path: config })).revision;
  await assert.rejects(
    api("fileSave", { path: config, revision: rev, text: "{" }),
    /JSON/,
  );
  w(config, '{"cap":99}');
  await assert.rejects(
    api("fileSave", { path: config, revision: rev, text: "{}" }),
    /изменился/,
  );
  await assert.rejects(
    api("fileRead", { path: "config/../server.properties" }),
  );
  await assert.rejects(api("fileRead", { path: "world/level.dat" }));
  w(
    "crash-reports/crash-2026-server.txt",
    "Mod File: test.jar\nCaused by: java.lang.OutOfMemoryError: Java heap space",
  );
  await nav(1);
  await page.getByText("Проверить отчёт").click();
  await page.getByText("Переполнен heap Java").waitFor();
  await shot("report");
  console.log("File edits, undo, conflicts and crash analysis OK");
  await nav(0);
  if (install) {
    assert.equal((await state()).pack.targetJava, 17);
    await page
      .getByText("Установить Java 17 и запустить", { exact: true })
      .click();
    for (let i = 0; i < 180; i++) {
      const current = await state();
      if (current.error) throw Error(current.error);
      if (current.pid) break;
      if (i % 10 === 0) console.log(current.busy);
      await pause(1000);
    }
    const installed = (await state()).pack;
    assert.ok(installed.java.includes("temurin-17"));
    console.log("Temurin auto-install OK");
  } else {
    await page.getByText("Запустить", { exact: true }).click();
  }
  await wait(async () => (await state()).status === "online");
  await wait(async () => (await state()).metric.heapUsed > 0);
  const diag = await api("diagnose");
  assert.equal(diag.check.active, true);
  assert.equal(diag.check.local, true);
  assert.equal(diag.check.bound, false);
  assert.equal(diag.check.ready, false);
  assert.equal(diag.check.enabled, false);
  const metric = (await state()).metric;
  assert(
    metric.threads > 0 &&
      metric.heapUsed <= metric.heapCommitted &&
      metric.heapCommitted <= metric.heapMax &&
      metric.gcCount >= 0,
  );
  await assert.rejects(
    api("fileUndo", { path: config, revision: rev }),
    /останови/,
  );
  await assert.rejects(
    api("migrate", { name: "Next", candidate: "Other" }),
    /останови/,
  );
  await api("dismiss");
  await nav(5);
  await page.getByText("Потоки Java").waitFor();
  await shot("jvm");
  await nav(0);
  console.log("JVM metrics and live edit protection OK");
  const strip = page.getByRole("region", { name: "Текущая нагрузка" });
  const metricValue = (name) =>
    strip.getByRole("button", { name }).locator("strong").innerText();
  await wait(async () => (await metricValue(/CPU Java/)).includes("%"));
  assert.match(await metricValue(/Память Java/), /[МГ]Б/);
  assert.match(await metricValue(/CPU хоста/), /%/);
  assert.equal(await metricValue(/TPS/), "—"); // No Spark in the fixture.
  await strip.getByRole("button", { name: /CPU Java/ }).click();
  await page
    .locator(".actions button[aria-pressed=true]", { hasText: "CPU Java, %" })
    .waitFor();
  assert.match(await metricValue(/MSPT/), /—/);
  await strip.getByRole("button", { name: /TPS/ }).click();
  await page
    .locator(".actions button[aria-pressed=true]", { hasText: "TPS" })
    .waitFor();
  await nav(1);
  assert.match(await metricValue(/CPU Java/), /%/);
  await nav(0);
  for (const width of [390, 844, 1024, 1366]) {
    await page.setViewportSize({ width, height: 840 });
    assert.ok(
      await strip.evaluate((el) =>
        [...el.querySelectorAll("button")].every(
          (b) => b.scrollWidth <= b.clientWidth,
        ),
      ),
    );
  }
  console.log("Live overview, console, chart selection and mobile layout OK");
  await api("cmd", { cmd: "list" });
  await api("backup");
  await wait(async () => (await state()).pack.copies.length === 1);
  assert.ok((await state()).logs.some((l) => l.includes("save-on")));
  await page.getByText("● Работает").waitFor();
  await page
    .locator(".banner [role=status]", { hasText: "Работает" })
    .waitFor();
  await page.setViewportSize({ width: 1920, height: 1080 });
  const output = page.locator(".brief .output");
  const logSize = () => output.evaluate((el) => el.clientHeight);
  const before = await logSize();
  const input = page.getByLabel("Команда");
  await input.fill("list");
  await page.getByRole("button", { name: "Развернуть" }).click();
  assert.ok((await logSize()) > before);
  assert.equal(await input.inputValue(), "list");
  assert.ok(await page.locator(".strip").isVisible());
  assert.equal(await page.locator("h1").innerText(), "Обзор");
  await page.getByRole("button", { name: "Свернуть" }).click();
  assert.equal(await logSize(), before);
  await page.setViewportSize({ width: 1366, height: 840 });
  assert.ok((await logSize()) < before);
  await shot("online");
  console.log("UI, Java and live backup OK");
  await api("stop");
  await wait(async () => {
    let s = await state();
    return !s.pid && !s.busy && s.pack.copies.length === 2;
  });
  await wait(async () => (await metricValue(/CPU Java/)) === "—");
  assert.equal(await metricValue(/Память Java/), "—");
  if (install) {
    const java = (await state()).pack.java;
    const before = fs.statSync(java).mtimeMs;
    await api("start");
    await wait(async () => (await state()).status === "online");
    const restarted = await state();
    assert.equal(restarted.pack.java, java);
    assert.equal(fs.statSync(java).mtimeMs, before);
    assert.equal(
      restarted.logs.filter((s) => s.includes("Проверка Eclipse Temurin"))
        .length,
      1,
    );
    await api("stop");
    await wait(async () => {
      const s = await state();
      return !s.pid && !s.busy && s.pack.copies.length === 3;
    });
    console.log("Temurin reuse OK");
  }
  write("servers/Other/server.jar", fs.readFileSync("tests/fixture.jar"));
  write("servers/Other/world/level.dat", "must survive");
  await assert.rejects(
    api("migrate", { name: "Next", candidate: "Other" }),
    /мира/,
  );
  assert.equal((await state()).id, "cte2");
  assert.equal(read("servers/Other/world/level.dat"), "must survive");
  write("servers/Update/server.jar", fs.readFileSync("tests/fixture.jar"));
  write("servers/Update/variables.txt", "MINECRAFT_VERSION=1.21.1\n");
  w("variables.txt", "MINECRAFT_VERSION=1.20.1\n");
  await assert.rejects(
    api("migrate", { name: "Next", candidate: "Update" }),
    /Версии Minecraft/,
  );
  write("servers/Update/variables.txt", "MINECRAFT_VERSION=1.20.1\n");
  write("servers/Update/config/demo/options.json", '{"cap":110}');
  w("ops.json", "[]");
  await nav(8);
  await page.getByText("Проверить папки", { exact: true }).click();
  await page.getByLabel("Чистая сборка").selectOption("Update");
  await page.getByLabel("Новый профиль").fill("Next");
  page.once("dialog", (d) => d.accept());
  await page.getByText("Создать копию и выбрать").click();
  await wait(async () => (await state()).id === "Next");
  assert.equal(read("servers/Next/world/level.dat"), "example data");
  assert.equal(read("servers/Next/ops.json"), "[]");
  assert.equal(
    read("servers/Next/server.properties"),
    read("servers/cte2/server.properties"),
  );
  assert.equal(read("servers/Next/config/demo/options.json"), '{"cap":110}');
  assert.equal(read("servers/cte2/config/demo/options.json"), '{"cap":99}');
  assert(!fs.existsSync(path.join(dir, "servers/Update/world")));
  write("servers/Next/world/level.dat", "new progress");
  await shot("transfer");
  page.once("dialog", (d) => d.accept());
  await page.getByText("Вернуться", { exact: true }).click();
  await wait(async () => (await state()).id === "cte2");
  assert.equal(read("servers/Next/world/level.dat"), "new progress");
  assert.equal(read("servers/cte2/world/level.dat"), "example data");
  console.log("Migration, source preservation and rollback OK");
  for (let i = 1; i < 10; i++) {
    await nav(i);
    await pause(140);
  }
  await nav(7);
  await shot("network");
  const cte = path.join(process.env.TEMP_K2, "cte-config");
  if (fs.existsSync(cte)) {
    const isolated = path.join(dir, "servers", "cte-metadata");
    fs.cpSync(cte, isolated, { recursive: true });
    await api("select", { id: "cte-metadata" });
    const sample = (await state()).pack;
    console.log(
      "Imported",
      sample.loader,
      sample.version,
      sample.mods.length,
      sample.plugins.sc,
      sample.plugins.ic?.length,
    );
    assert.ok(sample.loader.startsWith("Forge"));
    assert.equal(sample.plugins.sc.cap, 70);
    assert.equal(sample.plugins.ic.length, 2);
    await api("mods", {
      id: "cte-metadata",
      type: "ic",
      index: 0,
      chance: 0.02,
      initial: sample.plugins.ic,
    });
    assert.equal((await state()).pack.plugins.ic[0].persecond, 0.02);
    await api("save", {
      id: "cte-metadata",
      cfg: sample.cfg,
      props: { ...sample.props, "white-list": "false" },
    });
    assert.equal((await state()).pack.props["online-mode"], "false");
    await nav(0);
    await page.getByText("Обновить", { exact: true }).count();
    await page.getByRole("button", { name: "Обновить", exact: true }).click();
    await page.getByText(/Minecraft 1.20.1/).waitFor();
    await shot("cte");
    await nav(4);
    await shot("plugins");
    await nav(7);
  }
  await page.setViewportSize({ width: 390, height: 844 });
  await shot("mobile");
  assert.equal(await page.evaluate(() => document.body.scrollWidth), 390);
  await api("quit");
  await wait(() => child.exitCode !== null);
  await start(true);
  await page.goto(url);
  await page.getByText("Выбрать Koster2.key").waitFor();
  await page.locator(".offline-update summary").click();
  await page.getByLabel("Клиент ПК · Канал обновлений").selectOption("stable");
  await wait(
    () =>
      JSON.parse(read("data/v2/updates-pc/settings.json")).channel === "stable",
  );
  assert.equal(
    JSON.parse(read("data/v2/updates-server/settings.json")).channel,
    "beta",
  );
  await api("quit");
  await wait(() => child.exitCode !== null);
  console.log("Smoke passed");
}
run()
  .catch(async (e) => {
    console.error(e.message.replace(/#[a-f0-9]{64}/g, "#..."));
    process.exitCode = 1;
    try {
      if ((await api("state")).pid) {
        await api("stop");
        await pause(800);
      }
      await api("quit");
    } catch {}
  })
  .finally(async () => {
    if (b) await b.close();
    if (child && child.exitCode === null) {
      await pause(1200);
      if (child.exitCode === null) child.kill();
    }
  });

import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  House,
  Terminal,
  Users,
  Boxes,
  SlidersHorizontal,
  Activity,
  History,
  Network,
  Layers,
  Settings,
  Power,
  RefreshCw,
  Play,
  Square,
  RotateCcw,
  ArrowRight,
  Copy,
  Menu,
  Check,
  Save,
  AlertTriangle,
  ChevronRight,
  HardDrive,
  Clock,
  Folder,
  Search,
  Maximize2,
  Minimize2,
  Download,
} from "lucide-react";
import * as charts from "echarts/core";
import { LineChart } from "echarts/charts";
import { TooltipComponent, GridComponent } from "echarts/components";
import { CanvasRenderer } from "echarts/renderers";
import "./style.css";
charts.use([LineChart, TooltipComponent, GridComponent, CanvasRenderer]);
type V = Record<string, any>;
const key = location.hash.slice(1) || sessionStorage.getItem("k2") || "";
sessionStorage.setItem("k2", key);
history.replaceState(null, "", "/");
const api = async (op: string, args: V = {}) => {
  const r = await fetch("/api", {
    method: "POST",
    headers: {
      Authorization: "Bearer " + key,
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ ...args, op }),
    signal: AbortSignal.timeout(26000),
  });
  if (!r.ok) throw Error("Сессия истекла. Открой Костёр с ярлыка.");
  return await r.json();
};
const pages = [
  "Обзор",
  "Консоль",
  "Игроки",
  "Мир и сервер",
  "Моды",
  "Производительность",
  "Резервные копии",
  "Сеть и доступ",
  "Сборки",
  "Настройки",
  "Обновления",
];
const icons = [
  House,
  Terminal,
  Users,
  Settings,
  Boxes,
  Activity,
  History,
  Network,
  Layers,
  SlidersHorizontal,
  Download,
];
const states: V = {
  idle: "Остановлен",
  online: "Работает",
  starting: "Загружается",
  stopping: "Останавливается",
};
const bytes = (n: number) =>
  n == null
    ? "—"
    : n >= 1073741824
      ? (n / 1073741824).toFixed(1).replace(".", ",") + " ГБ"
      : (n / 1048576).toFixed(0) + " МБ";
const pct = (n: number | null) =>
  n == null ? "—" : n.toFixed(1).replace(".", ",") + "%";
const date = (t: number) =>
  new Date(t * 1000).toLocaleString("ru-RU", {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
const dur = (t: number) =>
  Math.floor(t / 3600) + " ч " + Math.floor((t % 3600) / 60) + " мин";
const flag = (o: V, k: string) => o[k] === true || o[k] === "true";
// The PC client can be newer than the paired server.
const legacyHost = (s: V) =>
  s.remote && /^2\.0\.0-beta\.[1-6](\.|$)/.test(s.version);
const Btn = ({
  children,
  ...props
}: React.ButtonHTMLAttributes<HTMLButtonElement>) => (
  <button type="button" {...props}>
    {children}
  </button>
);
function Row({
  title,
  desc,
  children,
}: {
  title: string;
  desc?: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="row">
      <div>
        <strong>{title}</strong>
        {desc && <small>{desc}</small>}
      </div>
      {children}
    </div>
  );
}
function App() {
  const [s, set] = useState<V>({}),
    [localUpdate, setLocalUpdate] = useState<V | null>(null),
    [later, defer] = useState<string[]>([]),
    [page, go] = useState(0),
    [field, pick] = useState("rss"),
    [err, error] = useState(""),
    [msg, notify] = useState(""),
    [pair, setPair] = useState(false),
    [pending, wait] = useState(false),
    [menu, toggle] = useState(false),
    [closed, close] = useState(false);
  const dirty = useRef(false),
    timer = useRef(0),
    seq = useRef(0),
    active = useRef(false);
  function toast(t: string) {
    notify(t);
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => notify(""), 4500);
  }
  async function refresh() {
    if (active.current) return;
    active.current = true;
    const i = ++seq.current;
    try {
      const r = await api("state");
      if (i !== seq.current) return;
      if (r.pair) {
        setPair(true);
        return;
      }
      if (r.error) {
        if (r.client) setPair(true);
        throw Error(r.error);
      }
      setPair(false);
      set(r.ok);
      error("");
    } catch (e: any) {
      error(e.message);
    } finally {
      active.current = false;
    }
  }
  useEffect(() => {
    if (closed) return;
    refresh();
    let i = setInterval(refresh, 2600);
    return () => clearInterval(i);
  }, [closed]);
  // Keep the PC updater available even when the server is offline or not paired.
  useEffect(() => {
    if (closed) return;
    let active = true;
    let busy = false;
    const poll = async () => {
      if (busy) return;
      busy = true;
      try {
        const v = await api("update", { action: "status", target: "local" });
        if (active && v.ok) setLocalUpdate(v.ok);
      } catch {
        /* The app may be restarting on a new loopback port. */
      } finally {
        busy = false;
      }
    };
    poll();
    const timer = setInterval(poll, 2600);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [closed]);
  const nav = (i: number) => {
    if (i === page) {
      toggle(false);
      return;
    }
    if (dirty.current && !confirm("Отменить несохранённые изменения?")) return;
    dirty.current = false;
    go(i);
    window.scrollTo(0, 0);
    toggle(false);
  };
  async function act(op: string, args: V = {}, note = "") {
    if (pending) return false;
    if (
      ["select", "quit", "forget", "start"].includes(op) &&
      dirty.current &&
      !confirm("Продолжить без сохранения изменений?")
    )
      return false;
    wait(true);
    seq.current++;
    try {
      let r = await api(op, { id: s.id, ...args });
      if (r.error) throw Error(r.error);
      if (op === "quit") {
        close(true);
        return true;
      }
      if (["save", "network", "select", "mods"].includes(op))
        dirty.current = false;
      if (op === "forget") {
        set({});
        setPair(true);
      }
      if (op === "select") go(0);
      if (note || r.ok === "busy")
        toast(
          r.ok === "busy"
            ? "Задача выполняется. Следи за статусом в панели."
            : note,
        );
      await refresh();
      return true;
    } catch (e: any) {
      toast(e.message);
      return false;
    } finally {
      wait(false);
    }
  }
  const p = s.pack,
    m = s.metric || {},
    online = s.status === "online",
    idle = s.status === "idle",
    locked = pending || !!s.busy || !!err;
  const ctx = {
    s,
    p,
    m,
    online,
    idle,
    locked,
    disconnected: !!err,
    field,
    pick,
    act,
    nav,
    toast,
    dirty,
    refresh,
    page,
  };
  const exit = () => act("quit");
  const updates: V[] = [
    localUpdate,
    localUpdate?.client && !pair && s.remote ? s.updates : null,
  ].filter(Boolean);
  const notice = updates.find(
    (u) =>
      (u.state.latest || u.state.result.message) &&
      !later.includes(
        String(u.client) + u.state.latest + u.state.result.message,
      ),
  );
  const updateAction = async (u: V, action: string, settings?: V) => {
    if (pending) return;
    if (
      action === "install" &&
      dirty.current &&
      !confirm(
        "При перезапуске панели несохранённые изменения пропадут. Продолжить?",
      )
    )
      return;
    const target = u.client || !localUpdate?.client ? "local" : "server";
    wait(true);
    try {
      const r = await api("update", {
        target,
        action,
        version: u.state.latest,
        settings,
      });
      if (r.error) throw Error(r.error);
      if (!r.ok) throw Error("Проверь подключение к серверу");
      if (target === "local") {
        const response = await api("update", { target, action: "status" });
        if (response.ok) setLocalUpdate(response.ok);
      } else await refresh();
    } catch (e: any) {
      toast(e.message);
    } finally {
      wait(false);
    }
  };
  const updatePanel = updates.map((u) => (
    <UpdatePanel
      key={String(u.client)}
      unit={u}
      pending={pending}
      playing={!u.client && !!s.pid}
      action={updateAction}
    />
  ));
  const toastBox = msg ? (
    <div role="status" onClick={() => notify("")} className="toast">
      {msg}
    </div>
  ) : null;
  if (closed)
    return (
      <section className="center">
        <h1>Панель закрыта</h1>
        <p>Теперь можно закрыть вкладку.</p>
      </section>
    );
  if (pair || !s.version)
    return (
      <section className="center">
        <div className="connect">
          <div className="art"></div>
          <div className="inset">
            <div className="brand">
              <img src="/fire.svg" />
              Костёр
            </div>
            <h1>
              {pair
                ? "Подключение к серверу"
                : err
                  ? "Нет связи с панелью"
                  : "Подключаюсь…"}
            </h1>
            {err && <p role="alert">{err}</p>}
            {pair && (
              <>
                <p>
                  На сервере открой «Сеть и доступ», включи управление и сохрани
                  настройки. Перенеси файл <b>data/v2/Koster2.key</b> на этот ПК
                  и выбери его здесь. Друзьям этот ключ не нужен.
                </p>
                <label className="file">
                  Выбрать Koster2.key
                  <input
                    type="file"
                    accept=".key"
                    onChange={async (e) => {
                      try {
                        const f = e.target.files?.[0];
                        if (!f) return;
                        if (f.size > 10000) throw Error();
                        const ticket = JSON.parse(await f.text());
                        if (!ticket.cert) throw Error();
                        await act("pair", { ticket });
                      } catch {
                        toast("Нужен файл ключа Костра 2.0");
                      }
                      e.target.value = "";
                    }}
                  />
                </label>
              </>
            )}
            <div className="actions">
              <Btn onClick={refresh}>
                <RefreshCw />
                Повторить
              </Btn>
              <Btn onClick={exit}>Закрыть</Btn>
            </div>
            {localUpdate?.client && (
              <details className="offline-update">
                <summary>
                  Обновления ПК ·{" "}
                  {localUpdate.state.latest || localUpdate.version}
                </summary>
                {updatePanel}
              </details>
            )}
          </div>
        </div>
        {toastBox}
      </section>
    );
  return (
    <div className={"app " + (menu ? "opened" : "")}>
      <aside>
        <div className="brand">
          <img src="/fire.svg" />
          Костёр <small>2.0 β</small>
        </div>
        <button className="profile" onClick={() => nav(8)}>
          <strong>{p?.cfg.name || "Выбрать сборку"}</strong>
          <small className={err ? "red" : online ? "ok" : ""}>
            ● {err ? "Нет связи" : states[s.status]}
          </small>
          <ChevronRight />
        </button>
        <nav>
          {pages.map((l, i) => {
            let Icon = icons[i];
            return (
              <Btn
                key={l}
                disabled={!p && ![0, 7, 8, 1, 10].includes(i)}
                aria-current={page === i ? "page" : undefined}
                onClick={() => nav(i)}
              >
                <Icon />
                {l}
                {i === 10 && notice && <span className="hot">●</span>}
              </Btn>
            );
          })}
        </nav>
        <div className="bottom">
          <div className="machine">
            <HardDrive />
            <div>
              {s.host}
              <small>
                {s.remote ? "Управление по LAN" : "Этот компьютер"} · {s.os}
              </small>
            </div>
          </div>
          <Btn
            onClick={exit}
            disabled={pending || (!s.remote && (!idle || !!s.busy))}
          >
            <Power />
            Закрыть панель
          </Btn>
        </div>
      </aside>
      <main className={page === 0 && p ? "overview" : undefined}>
        <header>
          <Btn className="hamb" onClick={() => toggle(!menu)}>
            <Menu />
          </Btn>
          <h1>{pages[page]}</h1>
          <span className={err ? "red" : "ok"}>
            {err ? "Связь прервана" : "● На связи"}
          </span>
          <Btn title="Обновить" aria-label="Обновить" onClick={refresh}>
            <RefreshCw />
          </Btn>
        </header>
        {page !== 10 && notice && (
          <div className="notice update-notice">
            <Download />
            <span>
              {notice.client ? "Клиент ПК" : "Сервер"} ·{" "}
              {notice.state.result.message ||
                (notice.state.queued
                  ? "Установка запланирована"
                  : "Доступна версия " + notice.state.latest)}
            </span>
            <Btn onClick={() => nav(10)}>Подробнее</Btn>
            {notice.state.ready &&
              !notice.state.queued &&
              !notice.state.result.message &&
              !notice.state.task && (
                <Btn
                  disabled={pending}
                  onClick={() => updateAction(notice, "install")}
                >
                  {!notice.client && s.pid
                    ? "После остановки"
                    : "Обновить сейчас"}
                </Btn>
              )}
            <Btn
              onClick={() =>
                defer([
                  ...later,
                  String(notice.client) +
                    notice.state.latest +
                    notice.state.result.message,
                ])
              }
            >
              Позже
            </Btn>
          </div>
        )}
        {err && (
          <div className="notice">Последние полученные данные. {err}</div>
        )}
        {s.error && (
          <div className="notice">
            <AlertTriangle />
            {s.error}
            <Btn onClick={() => act("dismiss")}>Скрыть</Btn>
          </div>
        )}
        {s.busy && <p className="notice">{s.busy}…</p>}
        <div key={s.id + "-" + page} className="body">
          {page === 10 ? (
            <>
              <p>
                Проверка при запуске и каждые 6 часов. Костёр загружает релизы
                из GitHub и проверяет подпись Ed25519 и SHA-256. На сервере
                установка ждёт остановки игры и завершения бэкапа.
              </p>
              {updatePanel}
              {s.remote && !s.updates && (
                <p>
                  Для удалённого обновления сервера один раз установи на него
                  beta.5 или новее вручную. Сейчас на сервере {s.version}.
                </p>
              )}
            </>
          ) : page === 7 ? (
            <Connection {...ctx} />
          ) : page === 8 || (!p && page !== 1) ? (
            <Profiles {...ctx} />
          ) : page === 0 ? (
            <Home {...ctx} />
          ) : page === 1 ? (
            <FullConsole {...ctx} />
          ) : page === 2 ? (
            <Players {...ctx} />
          ) : page === 4 ? (
            <ModTools {...ctx} />
          ) : page === 5 ? (
            <Stats {...ctx} />
          ) : page === 6 ? (
            <Backups {...ctx} />
          ) : (
            <SettingsPanel {...ctx} />
          )}
        </div>
      </main>
      {toastBox}
    </div>
  );
}
function UpdatePanel({ unit, playing, pending, action }: V) {
  const u = unit.state,
    prefs = u.settings,
    title = unit.client ? "Клиент ПК" : "Сервер";
  const disabled = pending || !!u.task || u.applying;
  const change = (patch: V) => action(unit, "settings", { ...prefs, ...patch });
  const toggle = (key: string, label: string, desc: string) => (
    <Row title={label} desc={desc}>
      <input
        aria-label={title + " · " + label}
        type="checkbox"
        checked={prefs[key]}
        onChange={(e) => {
          const value = e.target.checked;
          if (
            key === "automatic" &&
            value &&
            !confirm(
              "Устанавливать подписанные обновления без подтверждения? Панель будет перезапускаться. Несохранённые изменения могут пропасть.",
            )
          )
            return;
          change(
            key === "automatic" && value
              ? { check: true, download: true, automatic: true }
              : { [key]: value, ...(!value ? { automatic: false } : {}) },
          );
        }}
      />
    </Row>
  );
  return (
    <article className="update-panel">
      <div className="between">
        <h2>
          {title} ·{" "}
          {unit.os === "windows"
            ? "Windows"
            : unit.os === "macos"
              ? "macOS · Apple Silicon"
              : "Linux"}
        </h2>
        <span className={u.ready ? "ok" : "hot"}>
          {unit.version}
          {u.latest ? " → " + u.latest : ""}
        </span>
      </div>
      <p aria-live="polite">
        {u.applying
          ? "Перезапуск панели…"
          : u.task ||
            (u.queued
              ? playing
                ? "Ждём остановки Minecraft"
                : "Подготовка установки"
              : u.ready
                ? "Подпись и файл проверены"
                : u.latest
                  ? "Новая версия доступна"
                  : u.checked && !u.error
                    ? "Обновлений нет"
                    : "Проверка доступна вручную")}
        {u.checked ? " · " + date(u.checked) : ""}
      </p>
      {u.error && (
        <p className="red" role="alert">
          {u.error}
        </p>
      )}
      {u.result.message && (
        <div className="notice">
          {u.result.message}
          <Btn disabled={disabled} onClick={() => action(unit, "dismiss")}>
            Скрыть
          </Btn>
        </div>
      )}
      {u.notes && (
        <details open>
          <summary>Что нового</summary>
          <p>{u.notes}</p>
        </details>
      )}
      <div className="actions">
        {u.queued ? (
          <Btn disabled={disabled} onClick={() => action(unit, "cancel")}>
            Отменить установку
          </Btn>
        ) : (
          <>
            {u.latest && (
              <Btn
                className="primary"
                disabled={disabled}
                onClick={() => action(unit, u.ready ? "install" : "download")}
              >
                {u.ready
                  ? playing
                    ? "Обновить после остановки Minecraft"
                    : "Обновить сейчас"
                  : "Скачать обновление"}
              </Btn>
            )}
            <Btn disabled={disabled} onClick={() => action(unit, "check")}>
              <RefreshCw /> Проверить обновления
            </Btn>
          </>
        )}
      </div>
      <fieldset disabled={disabled || u.queued}>
        <Row
          title="Канал обновлений"
          desc="Beta включает стабильные и предварительные версии. Понижения версии не будет."
        >
          <select
            aria-label={title + " · Канал обновлений"}
            value={prefs.channel}
            onChange={(e) => change({ channel: e.target.value })}
          >
            <option value="stable">Stable</option>
            <option value="beta">Beta</option>
          </select>
        </Row>
        {toggle(
          "check",
          "Проверять автоматически",
          "При запуске и каждые 6 часов",
        )}
        {toggle(
          "download",
          "Скачивать автоматически",
          "Подготовить файл для установки",
        )}
        {toggle(
          "automatic",
          "Устанавливать автоматически",
          unit.client
            ? "Клиент перезапустится без подтверждения."
            : "Только при остановленной игре, без подтверждения.",
        )}
      </fieldset>
    </article>
  );
}
function Profiles({ s, act, locked, idle, p, nav, refresh }: V) {
  return (
    <>
      <article>
        <h2>Серверные сборки</h2>
        <p>
          Папка на сервере · <code>{s.path}/servers</code>
        </p>
        {s.profiles.map((v: string) => (
          <Row
            key={v}
            title={v === s.id && p ? p.cfg.name : v}
            desc={"servers/" + v}
          >
            {v === s.id && p ? (
              <Btn onClick={() => nav(3)}>
                Настроить <ArrowRight />
              </Btn>
            ) : (
              <Btn
                disabled={locked || !idle}
                onClick={() => act("select", { id: v })}
              >
                Выбрать
              </Btn>
            )}
          </Row>
        ))}
        {!s.profiles.length && (
          <p>Пока нет сборок. Добавь первую по инструкции ниже.</p>
        )}
        <div className="actions">
          <Btn onClick={refresh}>
            <RefreshCw />
            Проверить папки
          </Btn>
          <Btn onClick={() => nav(7)}>
            <Network />
            Сеть и доступ
          </Btn>
        </div>
      </article>
      {p && !legacyHost(s) && <Transfer {...{ s, p, act, locked, idle }} />}
      <article>
        <h2>Как добавить сборку</h2>
        <ol className="steps">
          <li>
            На{" "}
            <a
              href="https://www.curseforge.com/minecraft/search?class=modpacks"
              target="_blank"
              rel="noreferrer"
            >
              CurseForge
            </a>{" "}
            открой Files → нужную версию → Additional Files. Скачай{" "}
            <strong>Server Pack</strong>. Если его нет, проверь инструкцию
            автора. Для игры без модов подойдёт{" "}
            <a
              href="https://www.minecraft.net/download/server"
              target="_blank"
              rel="noreferrer"
            >
              сервер Minecraft
            </a>
            .
          </li>
          <li>
            На компьютере с Campfire Server распакуй файлы в{" "}
            <code>servers/survival/</code>. Имя папки можно заменить. Проверь,
            что внутри сразу лежит <code>server.jar</code> или папка{" "}
            <code>libraries</code> установленного Forge или NeoForge.
          </li>
          <li>
            Нажми «Проверить папки» и выбери сборку. В «Настройках» проверь
            память и Java. В режиме «Авто» Костёр скачает недостающую Java при
            первом запуске, если распознает версию игры.
          </li>
          <li>
            В разделе «Мир и сервер» прочитай EULA, прими её при согласии и
            сохрани параметры. Проверь «Сеть и доступ», затем нажми «Запустить»
            в «Обзоре».
          </li>
        </ol>
        <p>
          В архиве только установщик или скрипт запуска? Сначала подготовь
          сервер по инструкции автора. Костёр не запускает BAT и SH.
        </p>
      </article>
    </>
  );
}
function LiveMetrics({
  s,
  p,
  m,
  disconnected,
  online,
  page,
  nav,
  field,
  pick,
}: V) {
  const history = page === 5;
  const running = !!s.pid && m.at >= s.started;
  const spark = online && running;
  const tickHint = !p.plugins?.spark
    ? "Для замеров нужен Spark"
    : spark && m.tps == null
      ? "Ждём замер Spark"
      : "Последний замер Spark";
  const items = [
    [
      "rss",
      "Память Java",
      running ? bytes(m.rss) : "—",
      "Весь процесс Minecraft в оперативной памяти (RSS), включая heap",
    ],
    [
      "javaCpu",
      "CPU Java",
      running ? pct(m.javaCpu) : "—",
      "Доля всей мощности процессора, занятая Minecraft",
    ],
    [
      "cpu",
      "CPU хоста",
      pct(m.cpu),
      "Общая загрузка процессора на сервере, включая Minecraft",
    ],
    [
      "tps",
      "TPS",
      spark && m.tps != null ? m.tps.toFixed(1).replace(".", ",") : "—",
      tickHint,
    ],
    ...(history
      ? [
          [
            "mspt",
            "MSPT",
            spark && m.mspt != null
              ? m.mspt.toFixed(1).replace(".", ",") + " мс"
              : "—",
            "Медианное время тика по данным Spark",
          ],
          [
            "free",
            "Свободно",
            bytes(m.free),
            "Оперативная память, доступная системе",
          ],
        ]
      : [
          [
            "players",
            "Игроки",
            s.players.length + " / " + (p.props["max-players"] || 20),
            "Открыть список игроков",
          ],
          [
            "uptime",
            "Время работы",
            running ? dur(m.at - s.started) : "—",
            "Время с запуска сервера",
          ],
        ]),
  ];
  return (
    <section className="strip" aria-label="Текущая нагрузка">
      {items.map(([id, label, value, hint]) => (
        <button
          key={id}
          title={disconnected ? "Нет связи с сервером" : hint}
          aria-pressed={history ? field === id : undefined}
          onClick={() => {
            if (id === "players") return nav(2);
            pick(id === "uptime" ? "rss" : id);
            if (!history) nav(5);
          }}
        >
          <small>
            {label}
            {!history && <ChevronRight />}
          </small>
          <strong>{disconnected ? "—" : value}</strong>
        </button>
      ))}
    </section>
  );
}
function Home(x: V) {
  const { s, p, act, locked, online, idle, nav, toast } = x;
  const [expanded, expand] = useState(false);
  return (
    <>
      <section className={expanded ? "banner compact" : "banner"}>
        <h2>{p.cfg.name}</h2>
        <p>
          {[
            p.version,
            p.mc && "Minecraft " + p.mc,
            p.loader,
            p.mods.length +
              " " +
              ({ one: "мод", few: "мода", many: "модов", other: "модов" } as V)[
                new Intl.PluralRules("ru").select(p.mods.length)
              ],
          ]
            .filter(Boolean)
            .join("  ·  ")}
        </p>
        <div className="actions">
          <span
            className="server-state"
            data-state={x.disconnected ? "offline" : s.status}
            role="status"
          >
            {x.disconnected ? "Нет связи" : states[s.status]}
          </span>
          {idle ? (
            <Btn
              className="primary"
              disabled={locked || !!p.launchError}
              onClick={() => act("start")}
            >
              <Play />
              {!p.java && p.targetJava
                ? `Установить Java ${p.targetJava} и запустить`
                : "Запустить"}
            </Btn>
          ) : (
            <>
              <Btn
                disabled={locked || s.status === "stopping"}
                onClick={() =>
                  confirm("Остановить игру для всех?") && act("stop")
                }
              >
                <Square />
                Остановить
              </Btn>
              <Btn
                disabled={locked || !online}
                onClick={() =>
                  confirm("Перезапустить сервер?") && act("restart")
                }
              >
                <RotateCcw />
                Перезапустить
              </Btn>
            </>
          )}
          <Btn onClick={() => nav(3)}>Настроить</Btn>
        </div>
      </section>
      {(p.launchError || !p.eula || !p.java) && (
        <div className="notice">
          {p.launchError ||
            (!p.eula
              ? "Перед запуском прими EULA в разделе «Мир и сервер»."
              : p.targetJava
                ? `Костёр скачает Temurin ${p.targetJava} на сервер и проверит SHA-256. Системная Java останется без изменений.`
                : "Java не найдена. Выбери версию в «Настройках» и сохрани профиль.")}
          {!p.java && !p.targetJava && (
            <Btn onClick={() => nav(9)}>Выбрать Java</Btn>
          )}
        </div>
      )}
      <LiveMetrics {...x} />
      <div className={expanded ? "grid expanded" : "grid"}>
        <Console {...x} brief expanded={expanded} expand={expand} />
        <article>
          <h2>Подключение</h2>
          {s.listeners.length ? (
            s.listeners.map((a: string) => (
              <Row
                key={a}
                title={a.startsWith("100.") ? "Tailscale" : "Домашняя сеть"}
                desc={a}
              >
                <Btn
                  aria-label="Скопировать адрес"
                  onClick={() =>
                    navigator.clipboard
                      .writeText(a)
                      .then(() => toast("Адрес скопирован"))
                  }
                >
                  <Copy />
                </Btn>
              </Row>
            ))
          ) : (
            <p>
              {online
                ? "Нет активных игровых подключений к сети. Проверь интерфейсы."
                : "Адреса появятся после загрузки мира."}
            </p>
          )}
          <Btn onClick={() => nav(7)}>
            Проверить сеть <ArrowRight />
          </Btn>
          <hr />
          <h2>Копии мира</h2>
          <p>
            {p.copies.length
              ? "Последняя копия · " +
                date(Math.max(...p.copies.map((c: V) => c.time)))
              : "Копий пока нет"}
          </p>
          <div className="actions">
            <Btn onClick={() => nav(6)}>
              Все копии <ArrowRight />
            </Btn>
            <Btn
              disabled={locked || (!idle && !online) || !p.exists}
              onClick={() => act("backup", {}, "Копия создана")}
            >
              <History /> Создать копию
            </Btn>
          </div>
        </article>
      </div>
    </>
  );
}
function Console({ s, act, locked, online, brief, expand, expanded }: V) {
  const [cmd, change] = useState(""),
    [q, search] = useState(""),
    [pause, hold] = useState(false);
  const el = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const output = el.current;
    if (pause || !output) return;
    const follow = () => {
      output.scrollTop = output.scrollHeight;
    };
    follow();
    const observer = new ResizeObserver(follow);
    observer.observe(output);
    return () => observer.disconnect();
  }, [pause]);
  useEffect(() => {
    if (!pause && el.current) el.current.scrollTop = el.current.scrollHeight;
  }, [s.logs, pause]);
  return (
    <article className={"console " + (brief ? "brief" : "")}>
      <div className="between">
        {brief ? (
          <>
            <h2>Консоль</h2>
            <Btn
              onClick={() => expand(!expanded)}
              aria-expanded={expanded}
              aria-controls="overview-log"
            >
              {expanded ? (
                <>
                  Свернуть <Minimize2 />
                </>
              ) : (
                <>
                  Развернуть <Maximize2 />
                </>
              )}
            </Btn>
          </>
        ) : (
          <>
            <input
              aria-label="Поиск по консоли"
              placeholder="Поиск по консоли"
              value={q}
              onChange={(e) => search(e.target.value)}
            />
            <Btn onClick={() => hold(!pause)}>
              {pause ? "К последней строке" : "Пауза прокрутки"}
            </Btn>
          </>
        )}
      </div>
      <div className="output" id={brief ? "overview-log" : undefined} ref={el}>
        {!s.logs.length && "Здесь появятся сообщения сервера."}
        {s.logs
          .filter((t: string) => t.toLowerCase().includes(q.toLowerCase()))
          .map((l: string, i: number) => (
            <div
              key={i}
              className={
                /ERROR|FATAL|Exception/.test(l)
                  ? "red"
                  : /WARN/.test(l)
                    ? "hot"
                    : ""
              }
            >
              {l}
            </div>
          ))}
      </div>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (cmd && (await act("cmd", { cmd }))) change("");
        }}
      >
        <input
          disabled={!online || locked}
          value={cmd}
          onChange={(e) => change(e.target.value)}
          aria-label="Команда"
          placeholder={
            online
              ? "Введи команду без /"
              : s.status === "starting"
                ? "Дождись загрузки мира"
                : "Сервер не запущен"
          }
        />
        <button
          className="primary"
          aria-label="Отправить"
          disabled={!online || locked || !cmd}
        >
          <ArrowRight />
        </button>
      </form>
    </article>
  );
}
function Players({ s, p, act, locked, online }: V) {
  const [name, n] = useState("");
  const valid = /^[a-zA-Z0-9_]{1,16}$/.test(name);
  const cmd = (c: string) =>
    act("cmd", { cmd: c + " " + name }, "Команда отправлена");
  return (
    <>
      <article>
        <h2>Игроки в сети · {s.players.length}</h2>
        {s.players.length === 0 && <p>Сейчас никто не играет.</p>}
        {s.players.map((v: string) => (
          <Row
            title={v}
            key={v}
            desc={p.ops.includes(v) ? "Оператор" : "Игрок"}
          >
            <Btn onClick={() => n(v)}>Выбрать</Btn>
          </Row>
        ))}
      </article>
      <article>
        <h2>Управление игроком</h2>
        <p>
          Белый список {flag(p.props, "white-list") ? "включён" : "выключен"}.
          Подключение друзей идёт через Tailscale.
        </p>
        <input
          placeholder="Ник Minecraft"
          value={name}
          onChange={(e) => n(e.target.value)}
          list="known"
        />
        <datalist id="known">
          {p.known.map((k: string) => (
            <option key={k}>{k}</option>
          ))}
        </datalist>
        <fieldset disabled={locked || !online || !valid} className="actions">
          <Btn
            onClick={() =>
              cmd(p.white.includes(name) ? "whitelist remove" : "whitelist add")
            }
          >
            {p.white.includes(name) ? "Убрать из списка" : "Добавить в список"}
          </Btn>
          <Btn
            onClick={() =>
              confirm("Изменить права " + name + "?") &&
              cmd(p.ops.includes(name) ? "deop" : "op")
            }
          >
            {p.ops.includes(name) ? "Снять права" : "Сделать оператором"}
          </Btn>
          <Btn onClick={() => cmd("kick")}>Отключить</Btn>
        </fieldset>
        <p>
          Операторы · {p.ops.join(", ") || "нет"}
          <br />
          Белый список · {p.white.join(", ") || "пусто"}
        </p>
      </article>
    </>
  );
}
function JavaPicker({ p, cfg, set, act }: V) {
  const majors = [8, 17, 21, 25];
  const manual = majors.find((n) => cfg.runtime === "temurin-" + n);
  const major = cfg.runtime === "auto" ? p.recommended : manual;
  const available =
    major &&
    (p.runtime.includes("temurin-" + major) ||
      (p.cfg.runtime === cfg.runtime && p.java));
  const other = p.runtime.filter(
    (s: string) =>
      !["auto", "system", ...majors.map((n) => "temurin-" + n)].includes(s),
  );
  return (
    <>
      <Row
        title="Версия Java"
        desc={
          p.recommended
            ? `Для этой сборки рекомендуется Java ${p.recommended}.`
            : "Версия игры не определена. Авто использует runtime или системную Java. Если знаешь требования сборки, выбери версию вручную."
        }
      >
        <select
          aria-label="Версия Java"
          value={cfg.runtime}
          onChange={(e) => set("runtime", e.target.value)}
        >
          <option value="auto">
            Авто{p.recommended ? " · Java " + p.recommended : ""}
          </option>
          {majors.map((n) => (
            <option key={n} value={"temurin-" + n}>
              Temurin {n}
              {p.runtime.includes("temurin-" + n) ? " · установлена" : ""}
            </option>
          ))}
          <option value="system">Системная (PATH)</option>
          {other.map((s: string) => (
            <option key={s}>{s}</option>
          ))}
        </select>
      </Row>
      {major && !available && (
        <Row
          title={`Eclipse Temurin ${major}`}
          desc="Скачивается на сервер при запуске. Можно установить заранее. Системные настройки не меняются."
        >
          <Btn
            onClick={() =>
              act("installJava", { major }, `Java ${major} готова`)
            }
          >
            Установить Java {major}
          </Btn>
        </Row>
      )}
      {cfg.runtime !== p.cfg.runtime ? (
        <p>Сохрани настройки, чтобы применить выбор Java к этой сборке.</p>
      ) : (
        p.java && (
          <p>
            Java · <code>{p.java}</code>
          </p>
        )
      )}
    </>
  );
}
function SettingsPanel({ p, page, act, idle, locked, dirty, s }: V) {
  const [cfg, c] = useState<V>(p.cfg),
    [props, b] = useState<V>({ ...p.props }),
    [accept, eula] = useState(false);
  const set = (k: string, v: any, game = false) => {
    dirty.current = true;
    if (game) b({ ...props, [k]: v });
    else c({ ...cfg, [k]: v });
  };
  const field = (
    k: string,
    title: string,
    game = false,
    options?: string[],
    def?: any,
    desc?: string,
  ) => {
    const v = (game ? props : cfg)[k] ?? def;
    return (
      <Row key={k} title={title} desc={desc || k}>
        {options ? (
          <select
            aria-label={title}
            value={v}
            onChange={(e) => set(k, e.target.value, game)}
          >
            {options.map((o, i) => (
              <option value={o} key={i}>
                {o || "Автоматически"}
              </option>
            ))}
          </select>
        ) : typeof def === "boolean" || typeof v === "boolean" ? (
          <input
            aria-label={title}
            type="checkbox"
            checked={v === true || v === "true"}
            onChange={(e) =>
              set(k, game ? String(e.target.checked) : e.target.checked, game)
            }
          />
        ) : (
          <input
            aria-label={title}
            type={["name", "motd"].includes(k) ? "text" : "number"}
            value={v ?? ""}
            onChange={(e) =>
              set(
                k,
                game || k === "name" ? e.target.value : e.target.valueAsNumber,
                game,
              )
            }
          />
        )}
      </Row>
    );
  };
  const save = () => {
    if (
      props["online-mode"] !== p.props["online-mode"] &&
      !confirm(
        "Смена режима проверки аккаунтов изменит UUID игроков. Инвентарь и прогресс могут оказаться недоступны. Продолжить?",
      )
    )
      return;
    return act(
      "save",
      { cfg, props, accept, onlyProfile: page !== 3 },
      "Параметры сохранены",
    );
  };
  return (
    <article>
      <h2>
        {page === 3
          ? "Параметры мира"
          : page === 6
            ? "Хранение копий"
            : "Профиль и Java"}
      </h2>
      {!idle && <p>Для изменения параметров останови сервер.</p>}
      <fieldset disabled={!idle || locked}>
        {page === 3 ? (
          <>
            {field(
              "white-list",
              "Белый список Minecraft",
              true,
              undefined,
              false,
              "Друзьям из Tailscale отдельный список не требуется",
            )}
            {field(
              "online-mode",
              "Проверять аккаунты",
              true,
              undefined,
              true,
              "В выключенном режиме возможна подмена ника, в том числе ника оператора.",
            )}
            {field(
              "difficulty",
              "Сложность",
              true,
              ["peaceful", "easy", "normal", "hard"],
              "easy",
            )}
            {field(
              "gamemode",
              "Режим игры",
              true,
              ["survival", "creative", "adventure", "spectator"],
              "survival",
            )}
            {field(
              "motd",
              "Описание сервера",
              true,
              undefined,
              "A Minecraft Server",
            )}
            {field("max-players", "Количество мест", true, undefined, 20)}
            {field("server-port", "Игровой TCP-порт", true, undefined, 25565)}
            {field(
              "simulation-distance",
              "Дистанция симуляции",
              true,
              undefined,
              10,
            )}
            {field("view-distance", "Дальность обзора", true, undefined, 10)}
            {field(
              "spawn-protection",
              "Защита точки появления",
              true,
              undefined,
              16,
            )}
            {[
              ["pvp", "Урон между игроками"],
              ["allow-flight", "Разрешить полёт"],
              ["spawn-monsters", "Появление монстров"],
              ["spawn-animals", "Появление животных"],
              ["spawn-npcs", "Появление жителей"],
            ].map(([k, t]) =>
              field(k, t, true, undefined, k !== "allow-flight"),
            )}
            <p>
              При сохранении Костёр закрепит Minecraft за 127.0.0.1 и отключит
              RCON, Query, удалённый JMX и встроенное удалённое управление.
              Внешние подключения проходят через раздел «Сеть и доступ».
            </p>
            {!p.eula && (
              <label className="actions">
                <input
                  type="checkbox"
                  checked={accept}
                  onChange={(e) => eula(e.target.checked)}
                />
                Принимаю{" "}
                <a
                  href="https://aka.ms/MinecraftEULA"
                  target="_blank"
                  rel="noreferrer"
                >
                  Minecraft EULA
                </a>{" "}
                для этой сборки
              </label>
            )}
          </>
        ) : page === 6 ? (
          <>
            {field(
              "keep",
              "Сколько копий хранить",
              false,
              undefined,
              3,
              "От 1 до 30 на сборку. После создания новой копии Костёр удаляет самые старые ZIP сверх лимита. Архивы версии 1.2 хранятся отдельно.",
            )}
            {cfg.includeSimple != null &&
              (cfg.includeSimple || p.copies.some((item: V) => item.simple)) &&
              field(
                "includeSimple",
                "Общий лимит с SimpleBackups",
                false,
                undefined,
                false,
                "Разрешить Костру удалять старые полные ZIP мода вместе со своими. Расписание самого мода настраивается отдельно.",
              )}
            {field(
              "interval",
              "Интервал, мин",
              false,
              undefined,
              60,
              "От 10 до 1440. Укажи 0 для отключения расписания.",
            )}
            {field(
              "onStop",
              "Копировать после штатной остановки",
              false,
              undefined,
              true,
              "Включает копирование и при перезапуске Minecraft.",
            )}
          </>
        ) : (
          <>
            {field("name", "Название сборки")}
            <JavaPicker {...{ p, cfg, set, act }} />
            {field("entry", "Файл запуска", false, ["", ...p.jars])}
            {field("xms", "Начальный heap, ГБ")}
            {field(
              "xmx",
              "Максимальный heap, ГБ",
              false,
              undefined,
              9,
              "Оставь запас для нативной памяти JVM и операционной системы.",
            )}
            {field(
              "restart",
              "Перезапуск при сбое",
              false,
              undefined,
              false,
              "Не более двух повторов при последовательных быстрых сбоях.",
            )}
            {!legacyHost(s) &&
              field(
                "jvmMetrics",
                "Метрики JVM",
                false,
                undefined,
                true,
                "Heap, GC и потоки через встроенный Java-агент. Если загрузчик несовместим, отключи и перезапусти игру.",
              )}
            {s.os === "windows" &&
              field("preventSleep", "Не давать Windows уснуть во время игры")}
            <p>
              Мир · {p.world} ·{" "}
              {p.exists ? "На диске" : "Будет создан при запуске"}
            </p>
          </>
        )}
        <div className="actions">
          <Btn className="primary" onClick={save}>
            <Save />
            Сохранить
          </Btn>
        </div>
      </fieldset>
    </article>
  );
}
function Backups(x: V) {
  const { p, s, act, locked, idle, online } = x;
  return (
    <>
      <article>
        <div className="between">
          <h2>Мир {p.world}</h2>
          <Btn
            className="primary"
            disabled={locked || (!idle && !online) || !p.exists}
            onClick={() => act("backup", {}, "Копия создана")}
          >
            <History />
            Создать копию
          </Btn>
        </div>
        <p>
          На диске {bytes(p.copies.reduce((t: number, c: V) => t + c.bytes, 0))}{" "}
          ·{" "}
          {s.next
            ? "Следующая копия " + date(s.next)
            : p.cfg.interval
              ? "Во время игры каждые " + p.cfg.interval + " мин"
              : "Таймер выключен"}
          {p.cfg.onStop && " · При остановке"}
        </p>
        {s.busy && <p role="status">{s.busy}…</p>}
        {p.copies.some((item: V) => item.simple) && (
          <p>
            {p.cfg.includeSimple
              ? "Костёр и SimpleBackups · общий лимит " + p.cfg.keep
              : "Копии SimpleBackups хранятся отдельно от лимита Костра."}{" "}
            При восстановлении из SimpleBackups прежний мир останется в папке
            campfire-before-restore-… рядом с миром.
          </p>
        )}
        {!p.copies.length && (
          <p>
            Нет копий мира. Костёр сохраняет мир и данные игроков, моды и
            конфигурации в архив не входят.
          </p>
        )}
        {p.copies.map((c: V) => (
          <Row
            key={c.name}
            title={
              date(c.time) +
              "  ·  " +
              bytes(c.bytes) +
              (c.simple ? "  ·  SimpleBackups" : "  ·  Костёр")
            }
            desc={c.name + (c.old ? " · из Костра 1.2" : "")}
          >
            <Btn
              disabled={locked || !idle}
              onClick={() =>
                confirm(
                  "Восстановить " +
                    c.name +
                    "? " +
                    (c.simple
                      ? "Сначала проверим архив. Текущий мир останется в отдельной папке."
                      : "Перед заменой создадим копию текущего мира. Старые архивы сверх лимита будут удалены."),
                ) && act("restore", { name: c.name }, "Мир восстановлен")
              }
            >
              Восстановить
            </Btn>
          </Row>
        ))}
      </article>
      <SettingsPanel {...x} />
    </>
  );
}
function Connection({ s, act, locked, dirty, toast }: V) {
  const [delays, measure] = useState<V>({});
  const ping = async (ip: string) => {
    const show = (v: string) => measure((d) => ({ ...d, [ip]: v }));
    try {
      show("Проверяю…");
      const r = await api("ping", { ip });
      show(r.ok || "Повторить");
      if (r.error) toast(r.error);
    } catch (e: any) {
      show("Повторить");
      toast(e.message);
    }
  };
  const [n, set] = useState<V>(s.net),
    [status, info] = useState<V>({});
  const edit = (k: string, v: any) => {
    dirty.current = true;
    set({ ...n, [k]: v });
  };
  const save = (rotate = false) => {
    if (
      rotate &&
      !confirm("Старый ключ ПК перестанет работать. Выпустить новый?")
    )
      return;
    act("network", { net: n, rotate }, "Сеть сохранена. Проверяю подключения.");
  };
  const inspect = async () => {
    try {
      let r = await api(legacyHost(s) ? "tails" : "diagnose");
      if (r.error) throw Error(r.error);
      measure({});
      info(r.ok);
    } catch (e: any) {
      toast(e.message);
    }
  };
  return (
    <>
      <article>
        <h2>Игровой доступ</h2>
        <p>
          Предоставь другу доступ к серверу через Share в Tailscale. Вводить IP
          друга и ник здесь не нужно. Подключаться смогут все устройства,
          которым политика Tailscale разрешает доступ к игровому порту.
        </p>
        <fieldset disabled={locked || s.remote}>
          <Row
            title="Играть через Tailscale"
            desc={
              s.dev?.tail?.map((t: V) => t.ip).join(", ") ||
              "Интерфейс не обнаружен. Локальная сеть продолжит работать."
            }
          >
            <input
              type="checkbox"
              checked={n.tail}
              onChange={(e) => edit("tail", e.target.checked)}
            />
          </Row>
          <Row
            title="Играть с основного ПК по LAN"
            desc="Подключения с указанного ниже адреса в домашней сети"
          >
            <input
              type="checkbox"
              checked={n.game}
              onChange={(e) => edit("game", e.target.checked)}
            />
          </Row>
          <Row
            title="Управлять с основного ПК"
            desc="Зашифрованное соединение по домашней сети, TCP 38443"
          >
            <input
              type="checkbox"
              checked={n.manage}
              onChange={(e) => edit("manage", e.target.checked)}
            />
          </Row>
          <Row title="Домашний адрес сервера">
            <select
              value={n.host}
              onChange={(e) => edit("host", e.target.value)}
            >
              <option value="">Выбери LAN</option>
              {s.dev?.lan?.map((d: V) => (
                <option key={d.ip} value={d.ip}>
                  {d.ip} · {d.name}
                </option>
              ))}
            </select>
          </Row>
          <Row title="Адрес твоего основного ПК">
            <input
              placeholder="192.168.1.20"
              value={n.pc}
              onChange={(e) => edit("pc", e.target.value.trim())}
            />
          </Row>
          {!s.remote && (
            <div className="actions">
              <Btn className="primary" onClick={() => save()}>
                Сохранить сеть
              </Btn>
              {n.manage && (
                <Btn onClick={() => save(true)}>Перевыпустить ключ</Btn>
              )}
            </div>
          )}
        </fieldset>
        <p>
          {s.admin
            ? "Управление · " + s.admin
            : s.net.manage
              ? "Проверь выбранный адрес LAN и доступность порта управления."
              : "Удалённое управление выключено."}
        </p>
        {s.remote ? (
          <div className="actions">
            Настройки сети меняются на сервере.
            <Btn
              onClick={() =>
                confirm("Забыть привязку этого ПК?") && act("forget")
              }
            >
              Забыть ключ
            </Btn>
          </div>
        ) : (
          s.net.manage && (
            <p>
              Перенеси на свой ПК файл <code>{s.path}/data/v2/Koster2.key</code>{" "}
              и выбери его в Campfire-PC.exe. Не передавай этот файл друзьям.
            </p>
          )
        )}
      </article>
      <article>
        <h2>Диагностика</h2>
        <Row
          title="Активные игровые адреса"
          desc={s.listeners.join(" · ") || "Нет активных адресов"}
        />
        <p>
          Костёр не меняет Windows Firewall. Старое правило для конкретного IP
          друга может ограничить доступ новых устройств.
        </p>
        <Btn onClick={inspect}>
          <Network />
          Проверить Tailscale
        </Btn>
        {status.check && <NetworkResult {...{ status, toast }} />}
        {status.peers?.map((v: V) => (
          <Row
            key={v.ip}
            title={v.name || v.ip}
            desc={
              v.ip +
              " · " +
              (v.route === "—" ? "Нет активного маршрута" : v.route) +
              " · Получено " +
              bytes(v.rx) +
              (v.tx == null ? "" : " · Отправлено " + bytes(v.tx))
            }
          >
            {v.online ? (
              <Btn
                disabled={delays[v.ip] === "Проверяю…"}
                onClick={() => ping(v.ip)}
              >
                {delays[v.ip] || "Проверить пинг"}
              </Btn>
            ) : (
              "Не в сети"
            )}
          </Row>
        ))}
      </article>
    </>
  );
}
function Mods({ p, idle, online, act, locked, dirty }: V) {
  const pl = p.plugins,
    [sc, set] = useState(pl.sc),
    [q, query] = useState(""),
    [rules, change] = useState<V[]>(pl.ic || []);
  const command = (cmd: string) =>
    act("cmd", { cmd }, "Ответ появится в консоли");
  return (
    <>
      {sc ? (
        <article>
          <h2>Монстры · ServerCore</h2>
          <p>
            Сохраняется в config/servercore/config.yml. Параметры применятся при
            следующем запуске. Перед записью создаётся копия файла.
          </p>
          <fieldset disabled={locked || !idle}>
            <Row
              title="Лимит монстров"
              desc="Верхняя граница естественного появления около игрока. Повышение не гарантирует больше встреч."
            >
              <input
                type="number"
                aria-label="Лимит монстров"
                value={sc.cap}
                onChange={(e) => {
                  dirty.current = true;
                  set({ ...sc, cap: e.target.valueAsNumber });
                }}
              />
            </Row>
            <Row
              title="Интервал попыток, тики"
              desc="1 — каждый тик. Чем выше значение, тем реже игра пробует создавать монстров."
            >
              <input
                type="number"
                aria-label="Интервал попыток"
                value={sc.interval}
                onChange={(e) => {
                  dirty.current = true;
                  set({ ...sc, interval: e.target.valueAsNumber });
                }}
              />
            </Row>
            <Btn
              className="primary"
              onClick={() =>
                act(
                  "mods",
                  { type: "sc", ...sc, initial: pl.sc },
                  "ServerCore сохранён",
                )
              }
            >
              Сохранить
            </Btn>
          </fieldset>
          {online && (
            <div className="actions">
              <Btn onClick={() => command("servercore status")}>
                Проверить лимит в консоли
              </Btn>
            </div>
          )}
        </article>
      ) : (
        <article>
          <h2>Монстры</h2>
          <p>
            {pl.scFound
              ? "Формат ServerCore не распознан. Запись отключена."
              : "ServerCore не установлен. Стандартные настройки доступны в разделе «Мир и сервер»."}
          </p>
        </article>
      )}
      {pl.icFound && (
        <article>
          <h2>Правила спавна · In Control!</h2>
          <p>
            Шанс срабатывания отдельного правила за секунду, от 0 до 1.
            Остальные условия появления сохраняются.
          </p>
          <fieldset disabled={!idle || locked}>
            {rules.map((r: V, i: number) =>
              typeof r.persecond === "number" ? (
                <Row
                  key={i}
                  title={String(r.mob)}
                  desc={String(r.conditions?.dimension || "Все измерения")}
                >
                  <div className="actions">
                    <input
                      aria-label="Шанс"
                      type="number"
                      min="0"
                      max="1"
                      step="0.01"
                      value={r.persecond}
                      onChange={(e) => {
                        dirty.current = true;
                        change(
                          rules.map((v, j) =>
                            j === i
                              ? { ...v, persecond: e.target.valueAsNumber }
                              : v,
                          ),
                        );
                      }}
                    />
                    <Btn
                      onClick={() =>
                        act(
                          "mods",
                          {
                            type: "ic",
                            index: i,
                            chance: r.persecond,
                            initial: pl.ic,
                          },
                          "Правило сохранено",
                        )
                      }
                    >
                      <Save />
                      Сохранить
                    </Btn>
                  </div>
                </Row>
              ) : null,
            )}
            {!rules.length && <p>Нет совместимых правил в spawner.json.</p>}
          </fieldset>
        </article>
      )}
      {(pl.spark || pl.chunky) && (
        <article>
          <h2>Инструменты</h2>
          <fieldset disabled={!online || locked} className="actions">
            {pl.spark && (
              <Btn onClick={() => command("spark healthreport")}>
                Отчёт Spark
              </Btn>
            )}
            {pl.chunky && (
              <Btn onClick={() => command("chunky progress")}>
                Прогресс Chunky
              </Btn>
            )}
          </fieldset>
          <p>
            Для записи параметров останови сервер. Команды доступны во время
            игры.
          </p>
        </article>
      )}
      <article>
        <h2>Файлы модов · {p.mods.length}</h2>
        <input
          placeholder="Поиск по названию"
          value={q}
          onChange={(e) => query(e.target.value)}
        />
        <div className="list">
          {p.mods
            .filter((s: string) => s.toLowerCase().includes(q.toLowerCase()))
            .map((s: string) => (
              <div key={s}>{s}</div>
            ))}
        </div>
      </article>
    </>
  );
}
function Stats(x: V) {
  const { m, s, toast, act, online, p, field, pick } = x;
  const [period, range] = useState(3600),
    [data, set] = useState<V[]>([]),
    ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let on = true;
    async function refresh() {
      try {
        const r = await api("history", {
          id: s.id,
          since: period ? Math.floor(Date.now() / 1000) - period : s.started,
        });
        if (r.error) throw Error(r.error);
        if (on) set(r.ok);
      } catch (e: any) {
        if (on) toast(e.message);
      }
    }
    refresh();
    let i = setInterval(refresh, 15000);
    return () => {
      on = false;
      clearInterval(i);
    };
  }, [period, s.id, s.started]);
  useEffect(() => {
    if (!ref.current) return;
    const chart = charts.init(ref.current);
    chart.setOption({
      grid: { left: 55, right: 20, top: 15, bottom: 34 },
      tooltip: { trigger: "axis", renderMode: "richText" },
      xAxis: { type: "time", axisLabel: { color: "#b8c2ca" } },
      yAxis: {
        type: "value",
        splitLine: { lineStyle: { color: "#30383f" } },
        axisLabel: { color: "#b8c2ca" },
      },
      series: [
        {
          type: "line",
          symbol: data.length < 3 ? "circle" : "none",
          color: "#ffad72",
          data: data.map((o) => [
            o.at * 1000,
            o[field] == null
              ? null
              : [
                    "rss",
                    "free",
                    "heapUsed",
                    "heapCommitted",
                    "nonHeap",
                  ].includes(field)
                ? +(o[field] / 1073741824).toFixed(2)
                : +o[field].toFixed(2),
          ]),
        },
      ],
    });
    const resize = () => chart.resize();
    window.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("resize", resize);
      chart.dispose();
    };
  }, [data, field]);
  return (
    <>
      <LiveMetrics {...x} />
      <article>
        <div className="between">
          <h2>История нагрузки</h2>
          <select value={period} onChange={(e) => range(+e.target.value)}>
            {[
              [300, "5 минут"],
              [1800, "30 минут"],
              [3600, "1 час"],
              [0, "Игровая сессия"],
            ].map(([i, v]) => (
              <option key={i} value={i}>
                {v}
              </option>
            ))}
          </select>
        </div>
        <div className="actions">
          {[
            ["rss", "Java, ГБ"],
            ["heapUsed", "Heap, ГБ"],
            ["heapCommitted", "Выделено JVM, ГБ"],
            ["gcTime", "GC всего, мс"],
            ["threads", "Потоки"],
            ["free", "Доступно, ГБ"],
            ["javaCpu", "CPU Java, %"],
            ["cpu", "CPU хоста, %"],
            ["mspt", "MSPT"],
            ["tps", "TPS"],
          ]
            .filter(
              ([k]) =>
                !legacyHost(s) ||
                !["heapUsed", "heapCommitted", "threads", "gcTime"].includes(k),
            )
            .map(([k, t]) => (
              <Btn key={k} aria-pressed={field === k} onClick={() => pick(k)}>
                {t}
              </Btn>
            ))}
        </div>
        <div className="graph" ref={ref} />
        <small>
          Память и CPU обновляются каждые несколько секунд. TPS и MSPT — по
          последнему замеру Spark, обычно раз в 30 секунд.
        </small>
        {!data.some((d) => d[field] != null) && (
          <p>
            Пока нет замеров. История записывается во время игры каждые 10
            секунд. Для MSPT и TPS нужен Spark.
          </p>
        )}
      </article>
      {!legacyHost(s) && <JvmDetails {...{ m, online, p }} />}
      <article>
        <h2>Память и процессор</h2>
        {[
          ["Память Java в RAM", bytes(m.rss)],
          ["Heap по последнему отчёту Spark", m.heap || "—"],
          ["Костёр", bytes(m.panel)],
          ["Доступно системе", bytes(m.free) + " из " + bytes(m.total)],
          ["Подкачка системы", bytes(m.swap)],
          ["CPU хоста", pct(m.cpu)],
          ["CPU Java", pct(m.javaCpu)],
          ["Свободно на диске", bytes(m.disk)],
        ].map(([k, v]) => (
          <Row key={k} title={k}>
            {v}
          </Row>
        ))}
        {online && p.plugins.spark && (
          <Btn
            onClick={() =>
              act("cmd", { cmd: "spark healthreport" }, "Проверь консоль")
            }
          >
            Обновить отчёт Spark
          </Btn>
        )}
      </article>
    </>
  );
}
function JvmDetails({ m, online, p }: V) {
  const has = online && m.sampled;
  return (
    <article>
      <div className="between">
        <h2>Память JVM</h2>
        {!!has && (
          <small>
            Замер в {new Date(m.sampled * 1000).toLocaleTimeString("ru-RU")}
          </small>
        )}
      </div>
      {!has ? (
        <p>
          {!p.cfg.jvmMetrics
            ? "Включи «Метрики JVM» в настройках профиля."
            : online
              ? "Ждём данные от Java-агента. Первый замер обычно приходит через несколько секунд."
              : "Метрики появятся после запуска Java."}
        </p>
      ) : (
        <>
          <Row
            title="Занято в heap"
            desc={"JVM выделила " + bytes(m.heapCommitted)}
          >
            {bytes(m.heapUsed)} из {bytes(m.heapMax)}
          </Row>
          <progress
            className="heapGauge"
            aria-label="Использование heap"
            value={m.heapUsed}
            max={Math.max(1, m.heapMax)}
          />
          <Row
            title="Вне heap"
            desc="Области JVM, включая Metaspace и кэш кода"
          >
            {bytes(m.nonHeap)}
          </Row>
          <Row title="Потоки Java">{m.threads}</Row>
          <Row
            title="Сборки мусора"
            desc={"Время GC за последние 5 секунд · " + m.gcDelta + " мс"}
          >
            {m.gcCount} · {m.gcTime.toLocaleString("ru-RU")} мс всего
          </Row>
          <small>
            Время работы сборщиков не равно времени остановки всех потоков.
            Память процесса целиком показана ниже.
          </small>
        </>
      )}
    </article>
  );
}
function NetworkResult({ status, toast }: V) {
  const c = status.check,
    dest = status.ip && c.port ? status.ip + ":" + c.port : "";
  async function copy() {
    try {
      await navigator.clipboard.writeText(
        "tailscale ping --c 3 " +
          status.ip +
          "\nTest-NetConnection " +
          status.ip +
          " -Port " +
          c.port,
      );
      toast("Команды для PowerShell скопированы");
    } catch {
      toast("Буфер обмена недоступен");
    }
  }
  return (
    <section className="checks">
      <Row title="Tailscale" desc={status.problem || status.ip || "Нет адреса"}>
        {status.state}
      </Row>
      <Row
        title="Minecraft на сервере"
        desc={c.port ? "127.0.0.1:" + c.port : "Сервер остановлен"}
      >
        <span className={c.local ? "ok" : "hot"}>
          {c.local ? "TCP отвечает" : c.active ? "Нет ответа" : "Не запущен"}
        </span>
      </Row>
      <Row title="Адрес для друзей" desc={dest || "Нет адреса"}>
        <span className={c.bound ? "ok" : "hot"}>
          {c.bound ? "Порт слушается" : c.enabled ? "Ожидание" : "Отключено"}
        </span>
      </Row>
      <p>{c.hint}</p>
      {c.ready && (
        <Btn onClick={copy}>
          <Copy />
          Скопировать проверку для друга
        </Btn>
      )}
      <small>
        Проверено в {new Date(c.at * 1000).toLocaleTimeString("ru-RU")}. Direct
        означает прямой путь, DERP — передачу через ретранслятор. При Share
        обратный пинг может быть недоступен. Входящий TCP проверяет друг со
        своего ПК.
      </small>
    </section>
  );
}
function Transfer({ s, p, act, locked, idle }: V) {
  const [candidate, pick] = useState(""),
    [name, set] = useState("");
  const choices = s.profiles.filter((id: string) => id !== s.id);
  return (
    <article>
      <h2>Обновление сборки</h2>
      {p.previous && (
        <Row
          title={"Предыдущая сборка · " + p.previous}
          desc="Вернёшься к её миру. Новая папка и прогресс в ней сохранятся отдельно."
        >
          <Btn
            disabled={locked || !idle}
            onClick={() =>
              confirm("Вернуться к профилю «" + p.previous + "» и его миру?") &&
              act("revertPack", {}, "Выбран предыдущий профиль")
            }
          >
            <RotateCcw />
            Вернуться
          </Btn>
        </Row>
      )}
      <p>
        Положи новую версию той же сборки в отдельную папку внутри{" "}
        <code>servers/</code>. Используй готовый сервер без мира. Старую папку
        оставь на месте.
      </p>
      {!p.exists ? (
        <small>Сначала выбери профиль с существующим миром.</small>
      ) : !choices.length ? (
        <small>После распаковки нажми «Проверить папки» выше.</small>
      ) : (
        <>
          <fieldset disabled={locked || !idle}>
            <Row
              title="Чистая сборка"
              desc="Моды и их конфиги возьмём из этой папки"
            >
              <select
                aria-label="Чистая сборка"
                value={candidate}
                onChange={(e) => pick(e.target.value)}
              >
                <option value="">Выбери папку</option>
                {choices.map((id: string) => (
                  <option key={id}>{id}</option>
                ))}
              </select>
            </Row>
            <Row
              title="Новый профиль"
              desc="Свободное имя для копии с твоим миром"
            >
              <input
                aria-label="Новый профиль"
                placeholder="Например, exile-next"
                value={name}
                onChange={(e) => set(e.target.value)}
              />
            </Row>
            <p>
              Из <strong>{s.id}</strong> скопируем мир{" "}
              <strong>{p.world}</strong>, списки игроков, EULA,
              server.properties и настройки панели. Костёр создаст ZIP мира по
              обычным правилам хранения. Проверь совместимость модов и версию
              Minecraft перед запуском.
            </p>
            <Btn
              className="primary"
              disabled={!choices.includes(candidate) || !name.trim()}
              onClick={() =>
                confirm(
                  "Доверяешь сборке «" +
                    candidate +
                    "»? Создать «" +
                    name +
                    "» и переключиться без запуска игры?",
                ) &&
                act(
                  "migrate",
                  { candidate, name },
                  "Новый профиль выбран. Проверь настройки перед запуском.",
                )
              }
            >
              <Copy />
              Создать копию и выбрать
            </Btn>
          </fieldset>
          {!idle && <small>Останови сервер перед переносом мира.</small>}
        </>
      )}
    </article>
  );
}
function FullConsole(x: V) {
  const [data, set] = useState<V | null>(null),
    [busy, wait] = useState(false);
  const inspect = async (source = "") => {
    wait(true);
    try {
      const r = await api("report", { id: x.s.id, source });
      if (r.error) throw Error(r.error);
      set(r.ok);
    } catch (e: any) {
      x.toast(e.message);
    } finally {
      wait(false);
    }
  };
  return (
    <>
      {x.p && <LiveMetrics {...x} />}
      {!legacyHost(x.s) && (
        <article className="report">
          <div className="between">
            <h2>Разбор падения</h2>
            <Btn
              onClick={() => (data ? set(null) : inspect())}
              disabled={!x.p || busy}
            >
              {data ? "Закрыть" : busy ? "Чтение…" : "Проверить отчёт"}
            </Btn>
          </div>
          {data && (
            <>
              <div className="actions">
                <select
                  aria-label="Источник отчёта"
                  disabled={busy}
                  value={data.source}
                  onChange={(e) => inspect(e.target.value)}
                >
                  {data.files.map((n: string) => (
                    <option key={n}>{n}</option>
                  ))}
                </select>
                <Btn onClick={() => inspect(data.source)} disabled={busy}>
                  <RefreshCw />
                  Перечитать
                </Btn>
              </div>
              <small>
                {data.time ? date(data.time) + " · " : ""}Локальный анализ по
                признакам. Убедись, что выбран нужный запуск.
              </small>
              <h3>{data.result.title}</h3>
              <p>{data.result.hint}</p>
              {data.result.evidence.length > 0 && (
                <pre>{data.result.evidence.join("\n")}</pre>
              )}
            </>
          )}
        </article>
      )}
      <Console {...x} />
    </>
  );
}
function ModTools(x: V) {
  const [edit, show] = useState(false);
  if (legacyHost(x.s)) return <Mods {...x} />;
  function tab(on: boolean) {
    if (on === edit) return;
    if (x.dirty.current && !confirm("Отменить несохранённые изменения?"))
      return;
    x.dirty.current = false;
    show(on);
  }
  return (
    <>
      <div className="actions">
        <Btn aria-pressed={!edit} onClick={() => tab(false)}>
          <SlidersHorizontal />
          Параметры модов
        </Btn>
        <Btn aria-pressed={edit} onClick={() => tab(true)}>
          <Folder />
          Файлы конфигурации
        </Btn>
      </div>
      {edit ? <Files {...x} /> : <Mods {...x} />}
    </>
  );
}
function Files({ s, idle, locked, dirty, toast }: V) {
  const [names, list] = useState<string[]>([]),
    [query, filter] = useState(""),
    [file, update] = useState<V | null>(null),
    [text, write] = useState(""),
    [pending, wait] = useState(false),
    [error, fail] = useState("");
  const changed = !!file && text !== file.text;
  useEffect(() => {
    const leave = (e: BeforeUnloadEvent) => {
      if (changed) {
        e.preventDefault();
        e.returnValue = true;
      }
    };
    window.addEventListener("beforeunload", leave);
    return () => window.removeEventListener("beforeunload", leave);
  }, [changed]);
  async function perform(op: string, path = "") {
    if (pending) return;
    if (
      op === "fileRead" &&
      changed &&
      !confirm("Сбросить несохранённый текст?")
    )
      return;
    if (
      op === "fileUndo" &&
      !confirm("Заменить содержимое файла предыдущей версией?")
    )
      return;
    wait(true);
    fail("");
    try {
      const r = await api(op, {
        id: s.id,
        path,
        revision: file?.revision,
        text: op === "fileSave" ? text : undefined,
      });
      if (r.error) throw Error(r.error);
      if (op === "files") {
        list(r.ok);
        return;
      }
      update({ ...r.ok, path });
      write(r.ok.text);
      dirty.current = false;
      if (op !== "fileRead")
        toast(
          op === "fileSave"
            ? "Файл сохранён"
            : "Предыдущая версия восстановлена",
        );
    } catch (e: any) {
      fail(e.message);
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    perform("files");
  }, []);
  const visible = names.filter((name) =>
    name.toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <article>
      <div className="between">
        <h2>Конфиги · {s.id}</h2>
        <Btn onClick={() => perform("files")} disabled={pending}>
          <RefreshCw />
          Обновить список
        </Btn>
      </div>
      <p>
        Текстовые файлы до 256 КБ в config, defaultconfigs и serverconfig мира.
        Запись доступна после остановки игры.
      </p>
      {error && (
        <p role="alert" className="red">
          {error}
        </p>
      )}
      <div className="configBrowser">
        <div>
          <input
            aria-label="Найти файл"
            placeholder="Имя мода или файла"
            value={query}
            onChange={(e) => filter(e.target.value)}
          />
          <div className="configNames">
            {visible.map((name) => (
              <Btn
                key={name}
                disabled={pending}
                aria-pressed={name === file?.path}
                onClick={() => perform("fileRead", name)}
              >
                {name}
              </Btn>
            ))}
            {!visible.length && (
              <p>{pending ? "Чтение…" : "Нет подходящих файлов"}</p>
            )}
          </div>
        </div>
        {file ? (
          <div className="configPane">
            <strong>
              {file.path}
              {changed ? " · изменён" : ""}
            </strong>
            <textarea
              aria-label="Содержимое конфига"
              spellCheck={false}
              readOnly={locked || !idle || pending}
              value={text}
              onChange={(e) => {
                write(e.target.value);
                dirty.current = e.target.value !== file.text;
              }}
            />
            <div className="actions">
              <Btn
                className="primary"
                disabled={!changed || locked || !idle || pending}
                onClick={() => perform("fileSave", file.path)}
              >
                <Save />
                Сохранить файл
              </Btn>
              <Btn
                disabled={pending}
                onClick={() => perform("fileRead", file.path)}
              >
                Перечитать
              </Btn>
              {file.previous && (
                <Btn
                  disabled={changed || locked || !idle || pending}
                  onClick={() => perform("fileUndo", file.path)}
                >
                  <RotateCcw />
                  Вернуть предыдущий
                </Btn>
              )}
            </div>
            <small>
              {!idle
                ? "Сейчас только чтение."
                : file.path.endsWith(".json")
                  ? "Перед записью проверим JSON."
                  : "Проверку синтаксиса выполнит мод при запуске."}
            </small>
          </div>
        ) : (
          <p>Выбери файл для просмотра.</p>
        )}
      </div>
    </article>
  );
}
createRoot(document.getElementById("root")!).render(<App />);

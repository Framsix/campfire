use anyhow::{Context, Result, bail, ensure};
use axum::{
    Json, Router,
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use game::*;
use profile::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use subtle::ConstantTimeEq;
struct App {
    run: Mutex<Run>,
    actions: Mutex<()>,
    client: bool,
    quit: tokio::sync::Notify,
}
#[derive(Clone)]
struct Api {
    epoch: u64,
    app: Arc<App>,
    local: String,
    peer: Option<std::net::IpAddr>,
    secret: String,
}
fn txt<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn num(v: &Value, k: &str, lo: u64, hi: u64) -> Result<u64> {
    v[k].as_u64()
        .filter(|n| (lo..=hi).contains(n))
        .context("Значение вне диапазона")
}
fn hidden(c: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
impl App {
    fn record(&self, s: String) {
        self.run.lock().unwrap().push(&s)
    }
    fn warn(&self, s: String) {
        let mut r = self.run.lock().unwrap();
        if r.error != s {
            r.push(&s);
            r.error = s
        }
    }
    fn state(&self, remote: bool) -> Result<Value> {
        self.snapshot(remote, true)
    }
    fn snapshot(&self, remote: bool, retry: bool) -> Result<Value> {
        let id = self.run.lock().unwrap().id.clone();
        let ids = profiles();
        let mut err = String::new();
        let pack = if ids.contains(&id) {
            match Pack::open(&id).and_then(|p| p.view()) {
                Ok(v) => v,
                Err(e) => {
                    err = e.to_string();
                    Value::Null
                }
            }
        } else {
            Value::Null
        };
        let r = self.run.lock().unwrap();
        if retry && r.id != id {
            drop(r);
            return self.snapshot(remote, false);
        }
        ensure!(r.id == id, "Смена сборки");
        Ok(
            json!({"id":id,"version":env!("CARGO_PKG_VERSION"),"updates":r.updates.view(false),"remote":remote,"profiles":ids,"pack":pack,"status":r.status,"busy":r.busy,"pid":r.pid,"started":r.started,"next":r.next,"error":if err.is_empty(){&r.error}else{&err},"logs":r.lines,"net":r.net,"dev":r.devices,"listeners":r.listeners,"admin":r.admin,"metric":r.metric,"players":r.players,"host":sysinfo::System::host_name(),"os":std::env::consts::OS,"path":std::env::current_dir()?}),
        )
    }
    fn dispatch(self: Arc<Self>, v: Value, remote: bool) -> Result<Value> {
        let op = txt(&v, "op");
        let id = txt(&v, "id");
        match op {
            "state" => return self.state(remote),
            "history" => return history(id, v["since"].as_i64().unwrap_or(now() - 3600)),
            "tails" => return net::tails(),
            "diagnose" => return Ok(net::diagnose(&self)),
            "ping" => return net::ping(txt(&v, "ip")),
            "dismiss" => {
                self.run.lock().unwrap().error.clear();
                return Ok(json!(true));
            }
            _ => (),
        }
        let _g = self
            .actions
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Идёт другая операция"))?;
        ensure!(
            !self.run.lock().unwrap().updates.switching(),
            "Перезапуск панели"
        );
        match op {
            "select" => {
                self.run.lock().unwrap().idle()?;
                migrate::select(&self,id)?;
            }
            "network" => {
                ensure!(!remote, "Настройка сети доступна на сервере");
                let n: net::Network = serde_json::from_value(v["net"].clone())?;
                let rotate = v["rotate"] == true;
                net::configure(&n, rotate)?;
                let mut r = self.run.lock().unwrap();
                r.net = n;
                r.epoch += 1;
                r.error.clear()
            }
            _ => {
                ensure!(self.run.lock().unwrap().id == id, "Профиль изменился");
                let p = Pack::open(id)?;
                match op {
                    "report" => return report::inspect(&p,&v,&self),
                    "files" => return configs::list(&p),
                    "fileRead" | "fileUndo" | "fileSave" => {
                        if op!="fileRead" {self.run.lock().unwrap().idle()?;}
                        return configs::edit(&p,&v);
                    }
                    "migrate" | "revertPack" => migrate::run(&self,&p,&v)?,
                    "installJava" => runtime::prepare(&self, &p, num(&v, "major", 8, 25)? as u8)?,
                    "start" => {
                        if let Some(n) = p.target_java()
                            && p.executable().is_err()
                        {
                            ensure!(p.eula(), "Прими EULA в разделе «Мир и сервер»");
                            p.launch()?;
                            runtime::prepare(&self, &p, n)?;
                        }
                        start(self.clone(), p)?
                    }
                    "stop" | "restart" => {
                        let mut r = self.run.lock().unwrap();
                        ensure!(r.status != "stopping", "Уже останавливается");
                        r.send("stop")?;
                        r.restart = op == "restart";
                        r.status = "stopping".into();
                    }
                    "save" => {
                        self.run.lock().unwrap().idle()?;
                        p.save(
                            &serde_json::from_value(v["cfg"].clone())?,
                            serde_json::from_value(v["props"].clone())?,
                            v["accept"] == true,
                            v["onlyProfile"] == true,
                        )?;
                    }
                    "mods" => {
                        self.run.lock().unwrap().idle()?;
                        mods::change(&p, &v)?
                    }
                    "cmd" => {
                        let cmd = txt(&v, "cmd").trim().trim_start_matches('/');
                        let mut r = self.run.lock().unwrap();
                        ensure!(r.status == "online", "Дождись запуска");
                        r.send(cmd)?;
                        r.push(&format!("> {cmd}"));
                    }
                    "backup" | "restore" => {
                        if op == "restore" {
                            self.run.lock().unwrap().idle()?
                        }
                        job(
                            &self,
                            &p,
                            "manual",
                            if op == "restore" {
                                Some(txt(&v, "name"))
                            } else {
                                None
                            },
                        )?
                    }
                    _ => bail!("Неизвестная операция"),
                }
            }
        }
        Ok(json!(true))
    }
}
async fn route(api: Api, v: Value) -> Result<Value> {
    let app = api.app;
    let remote = api.peer.is_some();
    let op = txt(&v, "op");
    if op == "update" && (!app.client || txt(&v, "target") == "local") {
        ensure!(
            !remote || txt(&v, "target") == "server",
            "Неверная цель обновления"
        );
        return Ok(json!({"ok":update::request(&app,&v)?}));
    }
    if !remote && op == "quit" {
        let _g = app
            .actions
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Дождись завершения текущей операции"))?;
        app.run.lock().unwrap().idle()?;
        app.quit.notify_one();
        return Ok(json!({"ok":true}));
    }
    if app.client {
        if op == "forget" {
            if Path::new(net::CLIENT).exists() {
                fs::remove_file(net::CLIENT)?
            }
            return Ok(json!({"ok":true}));
        }
        if op == "pair" {
            let t: net::Ticket = serde_json::from_value(v["ticket"].clone())?;
            let test = net::remote(&t, &json!({"op":"state"})).await?;
            ensure!(test["ok"]["remote"] == true, "Проверь ключ управления");
            net::remember(&t)?;
            return Ok(json!({"ok":true}));
        }
        if !Path::new(net::CLIENT).exists() {
            return Ok(json!({"pair":true}));
        }
        let t = net::recall()?;
        return net::remote(&t, &v).await;
    }
    if matches!(op, "backup" | "restore" | "installJava" | "start" | "migrate" | "revertPack") {
        let b = app.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let res = b.clone().dispatch(v, remote);
            if let Err(e) = &res {
                b.warn(format!("{e:#}"))
            }
            let _ = tx.send(res);
        });
        return match tokio::time::timeout(Duration::from_secs(2), rx).await {
            Ok(x) => Ok(json!({"ok":x??})),
            Err(_) => Ok(json!({"ok":"busy"})),
        };
    }
    let value = tokio::task::spawn_blocking(move || app.dispatch(v, remote)).await??;
    Ok(json!({"ok":value}))
}
async fn endpoint(
    State(api): State<Api>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(v): Json<Value>,
) -> Response {
    let get = |k: &str| headers.get(k).and_then(|h| h.to_str().ok()).unwrap_or("");
    let good = if let Some(ip) = api.peer {
        ip == addr.ip()
            && get("origin").is_empty()
            && api.app.run.lock().unwrap().epoch == api.epoch
    } else {
        addr.ip().is_loopback()
            && get("host") == api.local
            && get("origin") == format!("http://{}", api.local)
    };
    if !good
        || !bool::from(
            get("authorization")
                .as_bytes()
                .ct_eq(format!("Bearer {}", api.secret).as_bytes()),
        )
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let client = api.app.client;
    let result = route(api, v)
        .await
        .unwrap_or_else(|e| json!({"error":format!("{e:#}"),"client":client}));
    ([("cache-control", "no-store")], Json(result)).into_response()
}
fn asset(mime: &'static str, data: &'static [u8]) -> Response {
    ([("content-type",mime),("x-content-type-options","nosniff"),("cache-control","no-store"),("referrer-policy","no-referrer"),("content-security-policy","default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")],data).into_response()
}
fn main() {
    if let Err(e) = launch_panel() {
        eprintln!("{e:#}");
        if Path::new("data/v2").is_dir() {
            let _ = atomic(Path::new("data/v2/start-error.txt"), format!("{e:#}"));
        }
        std::process::exit(1);
    }
}
fn launch_panel() -> Result<()> {
    if update::helper()? {
        return Ok(());
    }
    let runtime = tokio::runtime::Runtime::new()?;
    let switch = runtime.block_on(boot())?;
    runtime.shutdown_timeout(Duration::from_secs(2));
    if let Some(client) = switch {
        update::finish(client)?;
    }
    Ok(())
}
async fn boot() -> Result<Option<bool>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args: Vec<_> = std::env::args().collect();
    let client =
        args.contains(&"--client".to_string()) || args[0].to_lowercase().ends_with("-pc.exe");
    let headless = args.contains(&"--headless".to_string());
    let root = std::env::current_exe()?.parent().unwrap().to_owned();
    std::env::set_current_dir(root)?;
    for p in ["data", "data/v2", "servers", "backups"] {
        if !client || p.starts_with("data") {
            fs::create_dir_all(p)?;
            plain(Path::new(p))?;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions("data/v2", fs::Permissions::from_mode(0o700))?;
    }
    let tag = if client { "pc" } else { "host" };
    let link = format!("data/v2/{tag}.url.txt");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(if client {
            "data/v2/client.lock"
        } else {
            "data/host.lock"
        })?;
    if fs2::FileExt::try_lock_exclusive(&lock).is_err() {
        if !headless
            && let Ok(url) = fs::read_to_string(&link)
            && url.starts_with("http://127.0.0.1:")
        {
            open::that_detached(url)?;
        }
        return Ok(None);
    }
    let ids = if !client { profiles() } else { vec![] };
    let id = ["data/v2/selected.txt", "data/profile.txt"]
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .find(|s| ids.contains(s))
        .or_else(|| ids.first().cloned())
        .unwrap_or_default();
    let n = if client {
        net::Network::default()
    } else {
        net::load()?
    };
    let mut updates = update::load(client).unwrap_or_else(|e| update::disabled(e));
    updates.trial = args.iter().any(|a| a == "--trial");
    let app = Arc::new(App {
        run: Mutex::new(Run {
            updates,
            id,
            status: "idle".into(),
            net: n,
            ..Default::default()
        }),
        actions: Mutex::new(()),
        client,
        quit: Default::default(),
    });
    if !client {
        monitor(app.clone());
        tokio::spawn(net::supervisor(app.clone()));
        app.record("Костёр 2.0 · Панель готова".into());
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let local = listener.local_addr()?.to_string();
    let secret = net::token();
    let url = format!("http://{local}/#{secret}");
    let api = Api {
        epoch: 0,
        app: app.clone(),
        local: local.clone(),
        secret,
        peer: None,
    };
    let router = Router::new()
        .route(
            "/",
            get(|| async {
                asset(
                    "text/html; charset=utf-8",
                    include_bytes!("../dist/index.html"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async { asset("application/javascript", include_bytes!("../dist/app.js")) }),
        )
        .route(
            "/app.css",
            get(|| async { asset("text/css", include_bytes!("../dist/app.css")) }),
        )
        .route(
            "/fire.svg",
            get(|| async { asset("image/svg+xml", include_bytes!("../ui/fire.svg")) }),
        )
        .route(
            "/landscape.svg",
            get(|| async { asset("image/svg+xml", include_bytes!("../ui/landscape.svg")) }),
        )
        .route(
            "/golos.ttf",
            get(|| async { asset("font/ttf", include_bytes!("../ui/golos.ttf")) }),
        )
        .route("/api", post(endpoint))
        .with_state(api);
    atomic(Path::new(&link), &url)?;
    let ready = app.clone();
    tokio::spawn(async move {
        if let Err(e) = update::confirm(ready.clone(), local, url, headless).await {
            ready.warn(format!("Проверка обновления · {e:#}"));
            if ready.run.lock().unwrap().updates.trial {
                ready.quit.notify_one();
            }
        }
    });
    let signal = app.clone();
    ctrlc::set_handler(move || {
        let mut r = signal.run.lock().unwrap();
        if r.pid == 0 && r.busy.is_empty() {
            signal.quit.notify_one()
        } else if r.busy.is_empty() {
            let _ = r.send("stop");
        }
    })?;
    let shutdown = app.clone();
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move { shutdown.quit.notified().await })
    .await?;
    let _ = fs::remove_file(&link);
    drop(lock);
    let switching = app.run.lock().unwrap().updates.applying;
    Ok(switching.then_some(client))
}

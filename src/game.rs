use super::*;
use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{ChildStdin, Stdio};
use sysinfo::{Pid, ProcessesToUpdate, System};
const BACKUP_FAILURE: &str = "Ошибка резервного копирования";
#[derive(Default)]
pub struct Run {
    pub updates: update::Updates,
    pub id: String,
    pub status: String,
    pub busy: String,
    pub error: String,
    pub pid: u32,
    pub port: u16,
    pub started: i64,
    pub next: i64,
    pub epoch: u64,
    pub input: Option<ChildStdin>,
    pub players: BTreeSet<String>,
    pub lines: VecDeque<String>,
    pub ack: bool,
    pub admin: String,
    pub listeners: Vec<String>,
    pub net: net::Network,
    pub devices: Value,
    pub metric: Value,
    pub tps: Option<f64>,
    pub mspt: Option<f64>,
    pub heap: String,
    pub jvm: Value,
    pub wait: u8,
    pub spark: bool,
    pub restart: bool,
    pub crashes: u8,
}
impl Run {
    fn backup_succeeded(&mut self) {
        if self.error.starts_with(BACKUP_FAILURE) {
            self.error.clear();
        }
    }

    pub fn idle(&self) -> Result<()> {
        ensure!(!self.updates.switching(), "Идёт перезапуск панели");
        ensure!(
            self.pid == 0 && self.busy.is_empty(),
            "Сначала останови сервер и дождись завершения операции"
        );
        Ok(())
    }
    pub fn send(&mut self, cmd: &str) -> Result<()> {
        ensure!(
            !cmd.is_empty() && cmd.len() <= 1024 && !cmd.chars().any(char::is_control),
            "Введи одну команду"
        );
        let w = self.input.as_mut().context("Нет соединения с Java")?;
        writeln!(w, "{cmd}")?;
        w.flush()?;
        Ok(())
    }
    pub fn push(&mut self, text: &str) {
        if self.lines.len() >= 500 {
            self.lines.pop_front();
        }
        self.lines.push_back(format!(
            "{}  {}",
            chrono::Local::now().format("%H:%M:%S"),
            text.chars().take(1800).collect::<String>()
        ));
    }
    pub fn parse(&mut self, s: &str) {
        if let Some(raw) = s.strip_prefix("@campfire-jvm ") {
            let mut fields = raw.split_whitespace();
            let keys = [
                "heapUsed",
                "heapCommitted",
                "heapMax",
                "nonHeap",
                "threads",
                "gcCount",
                "gcTime",
                "gcDelta",
            ];
            let mut sample = json!({"sampled": now()});
            for key in keys {
                let Some(n) = fields.next().and_then(|v| v.parse::<u64>().ok()) else {
                    return;
                };
                sample[key] = json!(n);
            }
            if fields.next().is_none()
                && sample["heapUsed"].as_u64() <= sample["heapCommitted"].as_u64()
            {
                self.jvm = sample;
            }
            return;
        }
        if s.contains("[Server thread/INFO]")
            && let Some((_, msg)) = s.split_once("]: ")
        {
            if msg.starts_with("Done (") && self.status == "starting" {
                self.status = "online".into()
            }
            if msg == "Saved the game" {
                self.ack = true
            }
            if msg == "Stopping server" {
                self.status = "stopping".into()
            }
            if let Some((name, action)) = msg.split_once(' ')
                && nick(name)
            {
                if action == "joined the game" {
                    self.players.insert(name.to_owned());
                }
                if action == "left the game" {
                    self.players.remove(name);
                }
            }
        }
        if s.contains("spark-worker") || s.starts_with("> ") || self.wait > 0 {
            if s.contains("TPS from last") {
                self.wait = 1
            } else if s.contains("Tick durations (min/med") {
                self.wait = 2
            } else if s.contains("Memory usage:") {
                self.wait = 3
            } else if self.wait != 0 {
                let tail = s
                    .rsplit(']')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches('*');
                match self.wait {
                    1 => {
                        if let Ok(x) = tail.split(',').next().unwrap_or("").parse::<f64>() {
                            self.tps = Some(x)
                        }
                    }
                    2 => {
                        if let Some(x) = tail.split('/').nth(1).and_then(|v| v.parse::<f64>().ok())
                        {
                            self.mspt = Some(x)
                        }
                    }
                    3 => {
                        if tail.contains(" / ") {
                            self.heap = tail.chars().take(65).collect()
                        }
                    }
                    _ => (),
                }
                self.wait = 0;
            }
        }
        self.push(s)
    }
}
pub fn nick(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn reader(s: impl Read + Send + 'static, a: Arc<App>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let re = regex::Regex::new(r"\x1b\[[0-9;]*m|§[0-9a-fklmnor]").unwrap();
        for line in BufReader::new(s).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            let clean = re.replace_all(line.trim_end(), "");
            a.run.lock().unwrap().parse(&clean);
        }
    })
}
pub fn start(a: Arc<App>, p: Pack) -> Result<()> {
    let mut r = a.run.lock().unwrap();
    r.idle()?;
    ensure!(
        fs2::available_space(".")? > 1024 * 1024 * 1024,
        "Осталось меньше 1 ГБ свободного места"
    );
    ensure!(p.eula(), "Прими EULA в настройках сборки");
    ensure!(
        p.p.get("server-ip").is_some_and(|s| s == "127.0.0.1")
            && [
                "enable-rcon",
                "enable-query",
                "enable-jmx-monitoring",
                "management-server-enabled"
            ]
            .iter()
            .all(|k| p.p.get(*k).is_none_or(|v| v == "false")),
        "Сохрани настройки сборки, чтобы привязать Minecraft к 127.0.0.1 и отключить внешние службы"
    );
    validate(
        &p.p.iter()
            .filter(|(k, _)| EDIT.contains(&k.as_str()) && k.as_str() != "motd")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )?;
    p.world()?;
    let port = p.port()?;
    drop(std::net::TcpListener::bind(("127.0.0.1", port)).context("Игровой порт занят")?);
    for path in ["data/game.pid", "data/v2/game.pid"] {
        if let Some(pid) = fs::read_to_string(path)
            .ok()
            .and_then(|s| s.split_whitespace().next()?.parse::<u32>().ok())
        {
            let mut sys = System::new();
            let pid = Pid::from_u32(pid);
            sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            ensure!(
                sys.process(pid).is_none(),
                "Старый процесс ещё работает. Проверь PID {pid}"
            );
        }
    }
    let cfg = &p.cfg;
    ensure!(
        cfg.xms >= 1 && cfg.xms <= cfg.xmx && cfg.xmx <= 64,
        "Проверь Xms/Xmx"
    );
    if let Some(mem) = r.metric["total"].as_u64() {
        ensure!(
            (cfg.xmx as u64) << 30 < mem,
            "Xmx превышает доступную физическую память"
        )
    }
    let (_, args) = p.launch()?;
    let mut c = std::process::Command::new(p.executable()?);
    if cfg.jvm_metrics {
        let jar = inside(Path::new("data/v2"), "metrics.jar")?;
        atomic(&jar, include_bytes!("../dist/metrics.jar"))
            .context("Не удалось подготовить сбор метрик JVM")?;
        c.arg("-javaagent:../../data/v2/metrics.jar");
    }
    hidden(&mut c)
        .current_dir(&p.dir)
        .args([format!("-Xms{}G", cfg.xms), format!("-Xmx{}G", cfg.xmx)])
        .args([
            "-XX:+UseG1GC",
            "-Dfile.encoding=UTF-8",
            "-Dterminal.jline=false",
            "-Dterminal.ansi=false",
        ])
        .args(args)
        .arg("nogui")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in [
        "JAVA_TOOL_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "_JAVA_OPTIONS",
        "CLASSPATH",
    ] {
        c.env_remove(key);
    }
    let mut child = c.spawn().context("Ошибка запуска Java")?;
    r.started = now();
    r.pid = child.id();
    r.port = port;
    r.input = child.stdin.take();
    r.status = "starting".into();
    r.updates.failed_stop = false;
    r.tps = None;
    r.mspt = None;
    r.heap.clear();
    r.jvm = Value::Null;
    r.next = 0;
    r.restart = false;
    r.error.clear();
    r.spark = fs::read_dir(p.dir.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .to_lowercase()
                .starts_with("spark-")
        });
    if let Err(e) = atomic(Path::new("data/v2/game.pid"), r.pid.to_string()) {
        r.push(&e.to_string())
    }
    r.push(&format!(
        "Запуск {} · {} ГБ · TCP {port}",
        cfg.name, cfg.xmx
    ));
    let stdout = reader(child.stdout.take().unwrap(), a.clone());
    let stderr = reader(child.stderr.take().unwrap(), a.clone());
    drop(r);
    std::thread::spawn(move || {
        #[cfg(windows)]
        if p.cfg.prevent_sleep {
            unsafe {
                windows_sys::Win32::System::Power::SetThreadExecutionState(0x80000001);
            }
        }
        let code = child.wait();
        let _ = stdout.join();
        let _ = stderr.join();
        let _g = a.actions.lock().unwrap();
        let again;
        {
            let mut r = a.run.lock().unwrap();
            let normal = code.as_ref().is_ok_and(|c| c.success());
            if normal || now() - r.started > 600 {
                r.crashes = 0
            } else {
                r.crashes += 1
            }
            again =
                r.restart || (!normal && r.status != "stopping" && p.cfg.restart && r.crashes <= 2);
            r.pid = 0;
            r.jvm = Value::Null;
            r.input = None;
            r.players.clear();
            r.mspt = None;
            r.tps = None;
            r.heap.clear();
            r.status = "idle".into();
            r.port = 0;
            r.next = 0;
            let _ = fs::remove_file("data/v2/game.pid");
            r.push(&format!("Java завершена · {code:?}"));
            if !normal {
                r.updates.failed_stop = true;
                r.error = "Процесс Java завершился с ошибкой. Проверь консоль.".into()
            }
        }
        if code.is_ok_and(|s| s.success())
            && p.cfg.on_stop
            && p.world().is_ok_and(|w| w.join("level.dat").exists())
        {
            if let Err(e) = job(&a, &p, "stop", None) {
                a.run.lock().unwrap().updates.failed_stop = true;
                a.warn(format!("{e:#}"));
                return;
            }
        }
        if again {
            std::thread::sleep(Duration::from_secs(3));
            if let Err(e) = start(a.clone(), p) {
                a.warn(e.to_string())
            }
        }
    });
    Ok(())
}
pub fn job(a: &Arc<App>, p: &Pack, kind: &str, restore: Option<&str>) -> Result<()> {
    let live;
    {
        let mut r = a.run.lock().unwrap();
        live = r.pid > 0;
        ensure!(
            r.busy.is_empty() && (!live || (r.status == "online" && restore.is_none())),
            "Сервер занят или ещё работает"
        );
        r.busy = if restore.is_some() {
            "Восстановление мира"
        } else {
            "Копирование мира"
        }
        .into();
        r.ack = false;
    }
    let result = (|| -> Result<String> {
        if let Some(f) = restore {
            return backup::restore(p, f, |message| a.record(message));
        }
        if live {
            {
                let mut r = a.run.lock().unwrap();
                r.send("save-off")?;
                r.send("save-all flush")?;
            }
            let t = std::time::Instant::now();
            while !a.run.lock().unwrap().ack {
                ensure!(
                    t.elapsed().as_secs() < 90,
                    "Нет подтверждения save-all flush"
                );
                std::thread::sleep(Duration::from_millis(150))
            }
        }
        backup::create(p, kind, |message| a.record(message))
    })();
    let mut r = a.run.lock().unwrap();
    r.busy.clear();
    r.next = if p.cfg.interval > 0 && live {
        now() + 60 * p.cfg.interval as i64
    } else {
        0
    };
    if live {
        r.send("save-on").context("Проверь save-on в консоли")?;
    }
    let name = if restore.is_some() {
        result?
    } else {
        let name = result.context(BACKUP_FAILURE)?;
        r.backup_succeeded();
        name
    };
    r.push(&format!("Копии · {name}"));
    Ok(())
}
pub fn monitor(a: Arc<App>) {
    std::thread::spawn(move || {
        let mut sys = System::new();
        let mut i = 0u32;
        let db=rusqlite::Connection::open("data/v2/metrics.db").ok().filter(|c|c.execute_batch("CREATE TABLE IF NOT EXISTS samples(id TEXT,t INTEGER,body TEXT); CREATE INDEX IF NOT EXISTS it ON samples(id,t);").is_ok());
        loop {
            let (pid, id) = {
                let r = a.run.lock().unwrap();
                (r.pid, r.id.clone())
            };
            let me = Pid::from_u32(std::process::id());
            let java = Pid::from_u32(pid);
            sys.refresh_memory();
            sys.refresh_cpu_usage();
            sys.refresh_processes(ProcessesToUpdate::Some(&[me, java]), true);
            let game = sys.process(java).filter(|_| pid != 0);
            let t = now();
            let mut r = a.run.lock().unwrap();
            let m = json!({"at":t,"total":sys.total_memory(),"free":sys.available_memory(),"swap":sys.used_swap(),"cpu":sys.global_cpu_usage(),"rss":game.map(|x|x.memory()),"javaCpu":game.map(|x|x.cpu_usage()/sys.cpus().len().max(1) as f32),"panel":sys.process(me).map(|p|p.memory()),"disk":fs2::available_space(".").ok(),"tps":r.tps,"mspt":r.mspt,"heap":r.heap,"players":r.players.len()});
            let mut m = m;
            if pid != 0 && r.pid == pid && r.jvm["sampled"].as_i64().is_some_and(|at| t - at < 15) {
                if let Some(data) = r.jvm.as_object() {
                    m.as_object_mut().unwrap().extend(data.clone());
                }
            }
            r.metric = m.clone();
            let online = r.status == "online" && r.busy.is_empty();
            if online && r.spark && i % 15 == 0 {
                let command = if r.heap.is_empty() || i % 150 == 0 {
                    "spark healthreport"
                } else {
                    "spark tps"
                };
                let _ = r.send(command);
            }
            if online
                && r.next == 0
                && let Ok(p) = Pack::open(&id)
                && p.cfg.interval > 0
            {
                r.next = t + p.cfg.interval as i64 * 60
            }
            let auto = online && r.next > 0 && r.next <= t;
            drop(r);
            if let Some(c) = &db {
                if i % 5 == 0 && pid != 0 {
                    let _ = c.execute(
                        "INSERT INTO samples VALUES(?,?,?)",
                        rusqlite::params![id, t, m.to_string()],
                    );
                }
                if i % 1800 == 0 {
                    let _ = c.execute("DELETE FROM samples WHERE t<?", [t - 7 * 86400]);
                }
            }
            if auto
                && let Ok(_l) = a.actions.try_lock()
                && a.run.lock().unwrap().pid == pid
                && let Ok(p) = Pack::open(&id)
                && let Err(e) = job(&a, &p, "auto", None)
            {
                a.warn(format!("{e:#}"))
            }
            i = i.wrapping_add(1);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
#[test]
fn successful_backup_only_clears_backup_errors() {
    let mut run = Run::default();
    run.error = format!("{BACKUP_FAILURE}: world/test.dat");
    run.backup_succeeded();
    assert!(run.error.is_empty());
    run.error = "Нет соединения с Java".into();
    run.backup_succeeded();
    assert_eq!(run.error, "Нет соединения с Java");
}
pub fn history(id: &str, since: i64) -> Result<Value> {
    let db = rusqlite::Connection::open("data/v2/metrics.db")?;
    let mut q =
        db.prepare("SELECT body FROM samples WHERE id=? AND t>=? ORDER BY t DESC LIMIT 8640")?;
    let mut samples = vec![];
    for row in q.query_map((id, since), |r| r.get::<_, String>(0))? {
        samples.push(serde_json::from_str::<Value>(&row?)?)
    }
    samples.reverse();
    Ok(json!(samples))
}

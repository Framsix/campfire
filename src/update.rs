use super::*;
use ring::{digest, signature};
use semver::Version;
use std::io::Cursor;

mod apply;
#[cfg(test)]
mod flow;
#[cfg(test)]
mod tests;
pub use apply::{confirm, finish, helper};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const TRUST: &[u8; 32] = include_bytes!("release.pub");
const REPO: &str = "Framsix/campfire";
const LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Stable,
    Beta,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Settings {
    channel: Channel,
    check: bool,
    download: bool,
    automatic: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            channel: if VERSION.contains('-') {
                Channel::Beta
            } else {
                Channel::Stable
            },
            check: true,
            download: true,
            automatic: false,
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Outcome {
    message: String,
    blocked: String,
}
#[derive(Default, Serialize)]
pub struct Updates {
    settings: Settings,
    checked: i64,
    task: String,
    error: String,
    latest: String,
    notes: String,
    ready: bool,
    pub(crate) queued: bool,
    pub applying: bool,
    result: Outcome,
    #[serde(skip)]
    pub failed_stop: bool,
    #[serde(skip)]
    pub trial: bool,
}
impl Updates {
    pub fn view(&self, client: bool) -> Value {
        json!({"client":client,"os":std::env::consts::OS,"version":VERSION,"state":self})
    }
    pub fn switching(&self) -> bool {
        self.applying || self.trial
    }
}
fn dir(client: bool) -> Result<PathBuf> {
    let d = inside(
        Path::new("data/v2"),
        if client {
            "updates-pc"
        } else {
            "updates-server"
        },
    )?;
    fs::create_dir_all(&d)?;
    plain(&d)?;
    Ok(d)
}
fn asset(client: bool, win: bool) -> (&'static str, &'static str) {
    match (client, win) {
        (true, true) => ("Campfire-PC-Windows-x64.zip", "Campfire-PC.exe"),
        (_, false) if cfg!(target_os = "macos") => {
            ("Campfire-Server-macOS-arm64.tar.gz", "campfire")
        }
        (_, false) => ("Campfire-Server-Linux-x64.tar.gz", "campfire"),
        _ => ("Campfire-Server-Windows-x64.zip", "Campfire.exe"),
    }
}
#[derive(Deserialize)]
struct Manifest {
    schema: u8,
    repo: String,
    version: String,
    notes: String,
    assets: std::collections::BTreeMap<String, Artifact>,
}
#[derive(Deserialize)]
struct Artifact {
    size: usize,
    sha256: String,
    binary: String,
}
fn sha(b: &[u8]) -> String {
    digest::digest(&digest::SHA256, b)
        .as_ref()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}
fn newer(s: &str, channel: Channel, current: &Version) -> Option<Version> {
    let v = Version::parse(s).ok()?;
    (s.len() < 64
        && v.build.is_empty()
        && (v.pre.is_empty() || channel == Channel::Beta)
        && v.cmp_precedence(current).is_gt())
    .then_some(v)
}
fn authenticate(
    data: &[u8],
    sig: &[u8],
    expected: &str,
    channel: Channel,
    key: &[u8],
) -> Result<Manifest> {
    ensure!(
        data.len() <= 65536 && sig.len() == 64,
        "Некорректный формат подписи"
    );
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(data, sig)
        .map_err(|_| anyhow::anyhow!("Недействительная подпись обновления"))?;
    let m: Manifest = serde_json::from_slice(data)?;
    ensure!(
        m.repo == REPO
            && m.schema == 1
            && m.version == expected
            && m.notes.len() <= 12000
            && newer(expected, channel, &Version::parse(VERSION)?).is_some(),
        "Несовместимый выпуск или понижение версии"
    );
    Ok(m)
}
fn artifact(m: &Manifest, client: bool) -> Result<&Artifact> {
    let a = m
        .assets
        .get(asset(client, cfg!(windows)).0)
        .context("Нет файла для этой системы")?;
    ensure!(
        (1..=LIMIT).contains(&a.size) && a.binary.len() == 64 && a.sha256.len() == 64,
        "Неверные параметры файла"
    );
    Ok(a)
}
fn checked_binary(bytes: &[u8], a: &Artifact, client: bool, win: bool) -> Result<Vec<u8>> {
    ensure!(
        bytes.len() == a.size && sha(bytes) == a.sha256,
        "Не совпадает SHA-256 архива"
    );
    let name = asset(client, win).1;
    let mut out = vec![];
    if win {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        let file = zip.by_name(name)?;
        ensure!(
            !file.is_symlink() && file.is_file(),
            "В архиве нет программы"
        );
        file.take((LIMIT + 1) as u64).read_to_end(&mut out)?;
    } else {
        let mut tar =
            tar::Archive::new(flate2::read::GzDecoder::new(bytes).take((LIMIT * 2) as u64));
        for file in tar.entries()? {
            let f = file?;
            if f.header().entry_type().is_file() && f.path()?.as_ref() == Path::new(name) {
                f.take((LIMIT + 1) as u64).read_to_end(&mut out)?;
                break;
            }
        }
    }
    ensure!(
        !out.is_empty() && out.len() <= LIMIT && sha(&out) == a.binary,
        "Не совпадает SHA-256 программы"
    );
    Ok(out)
}
fn bounded(dir: &Path, name: &str, max: usize) -> Result<Vec<u8>> {
    let f = fs::File::open(inside(dir, name)?)?;
    let mut b = vec![];
    f.take((max + 1) as u64).read_to_end(&mut b)?;
    ensure!(b.len() <= max, "Слишком большой файл");
    Ok(b)
}
fn cached(client: bool, v: &str, c: Channel) -> Result<Vec<u8>> {
    let root = dir(client)?;
    let m = authenticate(
        &bounded(&root, "update.json", 65536)?,
        &bounded(&root, "update.json.sig", 64)?,
        v,
        c,
        TRUST,
    )?;
    let a = artifact(&m, client)?;
    checked_binary(
        &bounded(&root, "package", a.size)?,
        a,
        client,
        cfg!(windows),
    )
}
fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("Campfire/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let u = a.url();
            if a.previous().len() < 5
                && u.scheme() == "https"
                && u.port().is_none()
                && matches!(
                    u.host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()?)
}
async fn get_bytes(
    h: &reqwest::Client,
    url: &str,
    limit: usize,
    progress: impl Fn(usize),
) -> Result<Vec<u8>> {
    let mut r = h
        .get(url)
        .send()
        .await
        .map_err(|e| e.without_url())
        .context("GitHub недоступен")?;
    ensure!(r.status() == 200, "GitHub · HTTP {}", r.status().as_u16());
    let mut b = Vec::new();
    while let Some(c) = r.chunk().await.map_err(|e| e.without_url())? {
        ensure!(b.len() + c.len() <= limit, "Ответ GitHub превышает лимит");
        b.extend_from_slice(&c);
        progress(b.len());
    }
    Ok(b)
}
#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    tag_name: String,
}
fn choose(rs: Vec<Release>, c: Channel, now: &Version) -> Option<Version> {
    rs.into_iter()
        .filter(|r| !r.draft && (!r.prerelease || c == Channel::Beta))
        .filter_map(|r| newer(r.tag_name.strip_prefix('v')?, c, now))
        .max()
}
fn base(v: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/v{v}")
}
async fn check(app: &Arc<App>, settings: Settings, only: Option<String>) -> Result<()> {
    ensure!(
        cfg!(any(
            all(target_arch = "x86_64", any(windows, target_os = "linux")),
            all(target_arch = "aarch64", target_os = "macos")
        )) && (!app.client || cfg!(windows)),
        "Для платформы нет автообновлений"
    );
    let h = http()?;
    let c = settings.channel;
    let v = if let Some(v) = only.as_ref() {
        v.clone()
    } else {
        let data = get_bytes(
            &h,
            &format!("https://api.github.com/repos/{REPO}/releases?per_page=100"),
            8 * 1024 * 1024,
            |_| {},
        )
        .await?;
        let next = choose(serde_json::from_slice(&data)?, c, &Version::parse(VERSION)?);
        let mut r = app.run.lock().unwrap();
        let u = &mut r.updates;
        u.checked = now();
        let Some(next) = next else {
            u.latest.clear();
            u.notes.clear();
            u.ready = false;
            return Ok(());
        };
        next.to_string()
    };
    let root = dir(app.client)?;
    let raw = get_bytes(&h, &format!("{}/update.json", base(&v)), 65536, |_| {}).await?;
    let sig = get_bytes(&h, &format!("{}/update.json.sig", base(&v)), 64, |_| {}).await?;
    let m = authenticate(&raw, &sig, &v, c, TRUST)?;
    let a = artifact(&m, app.client)?;
    let ready =
        bounded(&root, "package", a.size).is_ok_and(|b| b.len() == a.size && sha(&b) == a.sha256);
    {
        let mut r = app.run.lock().unwrap();
        let u = &mut r.updates;
        u.latest = v.clone();
        u.notes = m.notes.clone();
        u.ready = false;
        if !ready && !settings.download && only.is_none() {
            return Ok(());
        }
        u.task = "Скачивание".into();
    }
    if !ready {
        ensure!(
            fs2::available_space(".")? > 200 * 1024 * 1024,
            "Освободи 200 МБ для обновления"
        );
        let b = get_bytes(
            &h,
            &format!("{}/{}", base(&v), asset(app.client, cfg!(windows)).0),
            a.size,
            |size| {
                app.run.lock().unwrap().updates.task =
                    format!("Загрузка · {}%", size * 100 / a.size);
            },
        )
        .await?;
        checked_binary(&b, a, app.client, cfg!(windows))?;
        atomic(&root.join("package"), b)?;
    }
    atomic(&root.join("update.json"), raw)?;
    atomic(&root.join("update.json.sig"), sig)?;
    cached(app.client, &v, c)?;
    let mut r = app.run.lock().unwrap();
    let u = &mut r.updates;
    u.ready = true;
    if settings.automatic && u.result.blocked != v {
        u.queued = true;
    }
    Ok(())
}
fn begin(app: &Arc<App>, only: Option<String>) -> Result<()> {
    let settings = {
        let mut r = app.run.lock().unwrap();
        let u = &mut r.updates;
        ensure!(
            !u.switching() && u.task.is_empty() && !u.queued,
            "Уже есть задача обновления"
        );
        u.error.clear();
        u.task = "Проверка GitHub".into();
        u.settings
    };
    let a = app.clone();
    tokio::spawn(async move {
        let result = check(&a, settings, only).await;
        let mut r = a.run.lock().unwrap();
        r.updates.task.clear();
        if let Err(e) = result {
            r.updates.error = format!("{e:#}");
        }
    });
    Ok(())
}
pub fn request(app: &Arc<App>, v: &Value) -> Result<Value> {
    let action = txt(v, "action");
    let client = app.client;
    if action == "status" {
        return Ok(app.run.lock().unwrap().updates.view(client));
    }
    let _guard = app
        .actions
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Дождись завершения текущей операции"))?;
    let mut r = app.run.lock().unwrap();
    let u = &mut r.updates;
    ensure!(!u.switching() && u.task.is_empty(), "Дождись обновления");
    match action {
        "settings" => {
            ensure!(!u.queued, "Отмени отложенную установку");
            let cfg: Settings = serde_json::from_value(v["settings"].clone())?;
            ensure!(
                !cfg.automatic || (cfg.check && cfg.download),
                "Включи проверку и загрузку"
            );
            store(&dir(client)?.join("settings.json"), &cfg)?;
            let changed = cfg.channel != u.settings.channel;
            u.settings = cfg;
            if changed {
                u.ready = false;
                u.latest.clear();
                u.notes.clear();
                u.checked = 0;
                u.error.clear();
            }
            drop(r);
            if cfg.check {
                begin(app, None)?;
            }
        }
        "check" => {
            drop(r);
            begin(app, None)?;
        }
        "download" => {
            ensure!(
                !u.latest.is_empty() && txt(v, "version") == u.latest,
                "Проверь обновления"
            );
            let version = u.latest.clone();
            drop(r);
            begin(app, Some(version))?;
        }
        "install" => {
            ensure!(
                u.ready && txt(v, "version") == u.latest && !u.latest.is_empty(),
                "Версия изменилась. Проверь обновления"
            );
            u.failed_stop = false;
            u.queued = true;
            u.error.clear();
        }
        "cancel" => {
            u.queued = false;
            u.result.blocked = u.latest.clone();
            store(&dir(client)?.join("result.json"), &u.result)?;
        }
        "dismiss" => {
            u.result.message.clear();
            store(&dir(client)?.join("result.json"), &u.result)?;
        }
        _ => bail!("Неизвестная команда обновления"),
    }
    Ok(json!(true))
}
pub fn load(client: bool) -> Result<Updates> {
    let root = dir(client)?;
    let mut u = Updates::default();
    let config = root.join("settings.json");
    if config.exists() {
        u.settings = read(&config)?;
    }
    u.result = read(&root.join("result.json")).unwrap_or_default();
    if let Ok(b) = bounded(&root, "update.json", 65536)
        && let Ok(m) = serde_json::from_slice::<Manifest>(&b)
        && cached(client, &m.version, u.settings.channel).is_ok()
    {
        u.ready = true;
        u.latest = m.version;
        u.notes = m.notes;
    }
    Ok(u)
}
pub fn disabled(e: anyhow::Error) -> Updates {
    let mut u = Updates::default();
    u.settings.check = false;
    u.error = format!("Проверь настройки обновлений · {e:#}");
    u
}
fn activate(app: &Arc<App>) -> Result<()> {
    let Ok(_guard) = app.actions.try_lock() else {
        return Ok(());
    };
    let (version, channel, admin) = {
        let mut r = app.run.lock().unwrap();
        if !r.updates.queued || r.idle().is_err() || !r.updates.task.is_empty() {
            return Ok(());
        }
        r.updates.queued = false;
        ensure!(
            !r.updates.failed_stop,
            "Игра или резервное копирование завершились с ошибкой. Проверь мир перед установкой"
        );
        ensure!(
            app.client
                || !["data/game.pid", "data/v2/game.pid"]
                    .iter()
                    .any(|s| Path::new(s).exists()),
            "Проверь ранее запущенный процесс Minecraft"
        );
        r.updates.applying = true;
        (
            r.updates.latest.clone(),
            r.updates.settings.channel,
            !r.admin.is_empty(),
        )
    };
    apply::stage(app, &version, channel, admin)?;
    app.quit.notify_one();
    Ok(())
}
pub fn schedule(app: Arc<App>) {
    let installer = app.clone();
    tokio::spawn(async move {
        let mut next = tokio::time::interval(Duration::from_secs(6 * 3600));
        next.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            next.tick().await;
            if app.run.lock().unwrap().updates.settings.check {
                let _ = begin(&app, None);
            }
        }
    });
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if !installer.run.lock().unwrap().updates.queued {
                continue;
            }
            let a = installer.clone();
            if let Err(e) = tokio::task::spawn_blocking(move || activate(&a))
                .await
                .unwrap_or_else(|e| Err(e.into()))
            {
                let mut r = installer.run.lock().unwrap();
                let u = &mut r.updates;
                u.applying = false;
                u.error = format!("{e:#}");
                u.result.blocked = u.latest.clone();
                if let Ok(folder) = dir(installer.client) {
                    let _ = store(&folder.join("result.json"), &u.result);
                }
            }
        }
    });
}

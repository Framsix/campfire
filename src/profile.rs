use super::*;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Component;

pub type Props = BTreeMap<String, String>;
#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub name: String,
    pub xms: u32,
    pub xmx: u32,
    pub interval: u32,
    pub keep: usize,
    pub include_simple: bool,
    pub on_stop: bool,
    pub restart: bool,
    pub prevent_sleep: bool,
    pub jvm_metrics: bool,
    pub runtime: String,
    pub entry: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            name: String::new(),
            xms: 4,
            xmx: 9,
            interval: 60,
            keep: 3,
            include_simple: false,
            on_stop: true,
            restart: false,
            prevent_sleep: true,
            jvm_metrics: true,
            runtime: "auto".into(),
            entry: String::new(),
        }
    }
}
pub fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 150
        && !s.starts_with('.')
        && !s.ends_with(['.', ' '])
        && s.chars()
            .all(|c| c.is_alphanumeric() || " _-.()".contains(c))
        && !regex::Regex::new(r"(?i)^(con|prn|aux|nul|com\d|lpt\d)(\.|$)")
            .unwrap()
            .is_match(s)
}
pub fn plain(p: &Path) -> Result<()> {
    let m = p.symlink_metadata()?;
    ensure!(
        !m.is_symlink() && (m.is_dir() || m.is_file()),
        "Недопустимый тип файла {}",
        p.display()
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 1024 == 0,
            "Обнаружена точка повторной обработки"
        );
    }
    Ok(())
}
pub fn inside(root: &Path, rel: impl AsRef<Path>) -> Result<PathBuf> {
    let mut p = root.to_owned();
    plain(root)?;
    for c in rel.as_ref().components() {
        let Component::Normal(x) = c else {
            bail!("Недопустимый путь")
        };
        p.push(x);
        if p.try_exists()? || p.is_symlink() {
            plain(&p)?
        }
    }
    Ok(p)
}
pub fn atomic(p: &Path, b: impl AsRef<[u8]>) -> Result<()> {
    let mut t = tempfile::NamedTempFile::new_in(p.parent().context("Нет родительской папки")?)?;
    t.write_all(b.as_ref())?;
    t.as_file().sync_all()?;
    t.persist(p)?;
    Ok(())
}
pub fn store(p: &Path, v: &impl Serialize) -> Result<()> {
    atomic(p, serde_json::to_vec_pretty(v)?)
}
pub fn read<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    plain(p)?;
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
pub fn profiles() -> Vec<String> {
    let mut a = vec![];
    if let Ok(ls) = fs::read_dir("servers") {
        for f in ls.flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if safe(&n) && f.path().is_dir() && plain(&f.path()).is_ok() {
                a.push(n)
            }
        }
    }
    a.sort();
    a
}
pub fn props(text: &str) -> Props {
    text.lines()
        .filter_map(|s| s.trim_start().split_once('='))
        .filter(|(k, _)| !k.starts_with(['#', '!']))
        .map(|(k, v)| (k.trim().into(), v.trim().to_owned()))
        .collect()
}
pub fn merge(text: &str, mut x: Props) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if let Some((k, _)) = line.trim_start().split_once('=') {
            if x.contains_key(k.trim()) {
                continue;
            }
        }
        out.push_str(line);
        out.push('\n')
    }
    for (k, v) in &mut x {
        out.push_str(&format!("{k}={v}\n"))
    }
    out
}
pub fn runtime_names() -> Vec<String> {
    let mut r = vec!["auto".into(), "system".into()];
    if let Ok(ls) = fs::read_dir("runtimes") {
        for p in ls.flatten() {
            let n = p.file_name().to_string_lossy().to_string();
            if safe(&n)
                && inside(Path::new("runtimes"), Path::new(&n).join(java_bin()))
                    .is_ok_and(|f| f.is_file())
            {
                r.push(n)
            }
        }
    }
    r
}
pub fn java_bin() -> &'static str {
    if cfg!(windows) {
        "bin/java.exe"
    } else {
        "bin/java"
    }
}
pub fn java(name: &str) -> Result<PathBuf> {
    ensure!(
        runtime_names().iter().any(|r| r == name),
        "Неизвестный Java runtime"
    );
    if name == "auto" && Path::new("runtime").join(java_bin()).is_file() {
        return Ok(fs::canonicalize(Path::new("runtime").join(java_bin()))?);
    }
    if name == "system" || name == "auto" {
        #[cfg(target_os = "macos")]
        if let Some(home) = std::env::var_os("JAVA_HOME") {
            let f = PathBuf::from(home).join(java_bin());
            if f.is_absolute() && f.is_file() && f != Path::new("/usr/bin/java") {
                return Ok(f);
            }
        }
        for d in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
            let f = d.join(if cfg!(windows) { "java.exe" } else { "java" });
            // This launcher can open a system dialog when no JDK is installed.
            if cfg!(target_os = "macos") && f == Path::new("/usr/bin/java") {
                continue;
            }
            if d.is_absolute() && f.is_file() {
                return Ok(f);
            }
        }
        bail!("Добавь Java в runtime или runtimes")
    }
    Ok(fs::canonicalize(
        Path::new("runtimes").join(name).join(java_bin()),
    )?)
}
pub const EDIT: &[&str] = &[
    "white-list",
    "pvp",
    "allow-flight",
    "spawn-monsters",
    "spawn-animals",
    "spawn-npcs",
    "difficulty",
    "gamemode",
    "motd",
    "view-distance",
    "simulation-distance",
    "max-players",
    "spawn-protection",
    "server-port",
    "online-mode",
];
pub fn validate(x: &Props) -> Result<()> {
    for (k, v) in x {
        ensure!(
            EDIT.contains(&k.as_str())
                && v.len() < 301
                && !v.chars().any(char::is_control)
                && !v.ends_with('\\'),
            "Проверь поле {k}"
        );
        let n = v.parse::<u32>().unwrap_or(u32::MAX);
        ensure!(
            match k.as_str() {
                "motd" => true,
                "gamemode" =>
                    ["survival", "creative", "adventure", "spectator"].contains(&v.as_str()),
                "difficulty" => ["peaceful", "easy", "normal", "hard"].contains(&v.as_str()),
                "server-port" => (1024..=65535).contains(&n) && n != 38443,
                "view-distance" | "simulation-distance" => (2..=32).contains(&n),
                "max-players" => (1..=1000).contains(&n),
                "spawn-protection" => n <= 512,
                _ => matches!(v.as_str(), "true" | "false"),
            },
            "Проверь поле {k}"
        )
    }
    Ok(())
}
pub struct Pack {
    pub id: String,
    pub dir: PathBuf,
    pub cfg: Config,
    pub text: String,
    pub p: Props,
}
impl Pack {
    pub fn open(id: &str) -> Result<Self> {
        ensure!(safe(id), "Выбери сборку");
        let dir = inside(Path::new("servers"), id)?;
        ensure!(dir.is_dir(), "Папка отсутствует");
        let file = Path::new("data/v2").join(format!("profile-{id}.json"));
        let old = Path::new("data").join(format!("{id}.json"));
        let mut cfg: Config = if file.exists() {
            read(&file)?
        } else if old.exists() {
            let mut c: Config = read(&old)?;
            c.keep = 3;
            c
        } else {
            Config::default()
        };
        if cfg.name.is_empty() {
            cfg.name = if id == "cte2" {
                "Craft to Exile 2".into()
            } else {
                id.into()
            }
        }
        let path = inside(&dir, "server.properties")?;
        let text = if path.exists() {
            String::from_utf8(fs::read(&path)?).context("Сохрани server.properties в UTF-8")?
        } else {
            String::new()
        };
        let p = props(&text);
        Ok(Self {
            id: id.into(),
            dir,
            cfg,
            text,
            p,
        })
    }
    pub fn world(&self) -> Result<PathBuf> {
        let n = self
            .p
            .get("level-name")
            .map(String::as_str)
            .unwrap_or("world");
        ensure!(
            safe(n)
                && ![
                    "mods",
                    "config",
                    "libraries",
                    "logs",
                    "defaultconfigs",
                    "backups",
                    "versions"
                ]
                .contains(&n.to_lowercase().as_str()),
            "Проверь level-name"
        );
        inside(&self.dir, n)
    }
    pub fn port(&self) -> Result<u16> {
        let n = self
            .p
            .get("server-port")
            .map(String::as_str)
            .unwrap_or("25565")
            .parse::<u16>()?;
        ensure!(n > 1023 && n != 38443, "Недопустимый порт");
        Ok(n)
    }
    pub fn eula(&self) -> bool {
        inside(&self.dir, "eula.txt")
            .ok()
            .and_then(|f| fs::read_to_string(f).ok())
            .is_some_and(|s| props(&s).get("eula").is_some_and(|v| v == "true"))
    }
    pub fn launch(&self) -> Result<(String, Vec<String>)> {
        let jar = |f: &str| -> Result<_> {
            ensure!(
                safe(f) && f.ends_with(".jar") && inside(&self.dir, f)?.is_file(),
                "Выбери серверный JAR"
            );
            Ok(("Server JAR".to_string(), vec!["-jar".into(), f.into()]))
        };
        if !self.cfg.entry.is_empty() {
            return jar(&self.cfg.entry);
        }
        for (kind, base) in [
            ("NeoForge", "libraries/net/neoforged/neoforge"),
            ("Forge", "libraries/net/minecraftforge/forge"),
        ] {
            let path = inside(&self.dir, base)?;
            if path.is_dir() {
                let mut found = vec![];
                for d in fs::read_dir(&path)?.flatten() {
                    let rel = Path::new(base).join(d.file_name()).join(if cfg!(windows) {
                        "win_args.txt"
                    } else {
                        "unix_args.txt"
                    });
                    if inside(&self.dir, &rel)?.is_file() {
                        found.push(rel)
                    }
                }
                ensure!(found.len() <= 1, "Несколько установок {kind}");
                if let Some(f) = found.first() {
                    return Ok((
                        format!(
                            "{} {}",
                            kind,
                            f.parent().unwrap().file_name().unwrap().to_string_lossy()
                        ),
                        vec![format!("@{}", f.display().to_string().replace('\\', "/"))],
                    ));
                }
            }
        }
        for (k, f) in [
            ("Fabric", "fabric-server-launch.jar"),
            ("Quilt", "quilt-server-launch.jar"),
            ("Server JAR", "server.jar"),
            ("Vanilla", "minecraft_server.jar"),
        ] {
            if self.dir.join(f).is_file() {
                return Ok((k.into(), jar(f)?.1));
            }
        }
        bail!("Добавь подготовленную серверную сборку или выбери JAR")
    }
    pub fn save(&self, c: &Config, mut p: Props, accept: bool, only_profile: bool) -> Result<()> {
        ensure!(
            (1..=64).contains(&c.xms)
                && c.xms <= c.xmx
                && (2..=64).contains(&c.xmx)
                && (1..=30).contains(&c.keep)
                && (c.interval == 0 || (10..=1440).contains(&c.interval))
                && !c.name.trim().is_empty()
                && c.name.len() <= 150,
            "Проверь настройки памяти, копий и название"
        );
        ensure!(
            c.entry.is_empty()
                || (safe(&c.entry)
                    && c.entry.ends_with(".jar")
                    && inside(&self.dir, &c.entry)?.is_file()),
            "Проверь файл запуска"
        );
        let config = Path::new("data/v2").join(format!("profile-{}.json", self.id));
        if only_profile {
            return store(&config, c);
        }
        validate(&p)?;
        p.entry("white-list".into())
            .or_insert_with(|| self.p.get("white-list").cloned().unwrap_or("false".into()));
        p.insert("enforce-whitelist".into(), p["white-list"].clone());
        for (k, v) in [
            ("server-ip", "127.0.0.1"),
            ("enable-query", "false"),
            ("enable-rcon", "false"),
            ("enable-jmx-monitoring", "false"),
            ("management-server-enabled", "false"),
        ] {
            p.insert(k.into(), v.into());
        }
        let path = inside(&self.dir, "server.properties")?;
        if path.exists() {
            atomic(&self.dir.join("server.properties.koster-prev"), &self.text)?
        }
        atomic(&path, merge(&self.text, p))?;
        if accept && !self.eula() {
            atomic(&inside(&self.dir, "eula.txt")?, "eula=true\n")?
        }
        store(&config, c)
    }
    pub fn view(&self) -> Result<Value> {
        let mods = inside(&self.dir, "mods")?;
        let jars = |p: &Path| -> Vec<String> {
            fs::read_dir(p)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().extension() == Some(OsStr::new("jar")))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        };
        let mut list = jars(&mods);
        list.sort();
        let vars =
            props(&fs::read_to_string(inside(&self.dir, "variables.txt")?).unwrap_or_default());
        let visible: Props = self
            .p
            .iter()
            .filter(|(k, _)| EDIT.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let users = |f: &str| -> Vec<String> {
            let vs: Vec<Value> = inside(&self.dir, f)
                .and_then(|p| read(&p))
                .unwrap_or_default();
            vs.iter()
                .filter_map(|x| x["name"].as_str().map(String::from))
                .collect()
        };
        let world = self.world()?;
        let (loader, err) = match self.launch() {
            Ok((l, _)) => (l, String::new()),
            Err(e) => ("Не определён".into(), e.to_string()),
        };
        Ok(
            json!({"previous":migrate::previous(&self.id),"cfg":self.cfg,"props":visible,"jars":jars(&self.dir),"runtime":runtime_names(),"java":self.executable().ok(),"recommended":self.recommended(),"targetJava":self.target_java(),"loader":loader,"launchError":err,"eula":self.eula(),"mods":list,"world":world.file_name().unwrap_or_default().to_string_lossy(),"exists":world.join("level.dat").is_file(),"mc":vars.get("MINECRAFT_VERSION"),"version":vars.get("MODPACK_VERSION"),"white":users("whitelist.json"),"ops":users("ops.json"),"known":users("usercache.json"),"copies":backup::all(self)?,"plugins":mods::view(self,&list)}),
        )
    }
}

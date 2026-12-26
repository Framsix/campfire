use super::*;
use ring::digest::{Context as Hash, SHA256};
use std::io::BufReader;

const SUPPORTED: [u8; 4] = [8, 17, 21, 25];
const MB: u64 = 1024 * 1024;
const MAX_ARCHIVE: u64 = 180 * MB;
const MAX_TREE: u64 = 600 * MB;

// Called by the serialized, blocking action queue. Polling remains available.
pub fn prepare(app: &App, p: &Pack, n: u8) -> Result<()> {
    {
        let mut r = app.run.lock().unwrap();
        r.idle()?;
        r.error.clear();
        r.busy = format!("Подготовка Java {n}");
        r.push(&format!("Проверка Eclipse Temurin {n}"));
    }
    let result = tokio::runtime::Handle::current()
        .block_on(install(n, |s| app.run.lock().unwrap().busy = s));
    let mut r = app.run.lock().unwrap();
    r.busy.clear();
    result?;
    ensure!(p.id == r.id, "Сборка изменилась");
    r.push(&format!("Java {n} готова · runtimes/temurin-{n}"));
    Ok(())
}

fn from_mc(mc: &str) -> Option<u8> {
    let v = mc
        .trim()
        .trim_matches('"')
        .split('.')
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    match v.as_slice() {
        [1, 7..=16] | [1, 7..=16, _] => Some(8),
        [1, 18..=20] | [1, 18..=19, _] | [1, 20, 0..=4] => Some(17),
        [1, 20, 5..=6] | [1, 21] | [1, 21, _] => Some(21),
        [26, 1..=4] | [26, 1..=4, _] => Some(25),
        _ => None,
    }
}
fn jar_version(p: &Pack) -> Option<u8> {
    let (_, args) = p.launch().ok()?;
    if args.first()?.as_str() != "-jar" {
        return None;
    }
    let path = inside(&p.dir, args.get(1)?).ok()?;
    // Avoid re-reading the JAR central directory on each dashboard refresh.
    type Entry = (PathBuf, std::time::SystemTime, u64, Option<u8>);
    static LAST: Mutex<Option<Entry>> = Mutex::new(None);
    let m = path.metadata().ok()?;
    let modified = m.modified().ok()?;
    let mut cached = LAST.lock().ok()?;
    if let Some((old, stamp, size, major)) = &*cached
        && old == &path
        && *stamp == modified
        && *size == m.len()
    {
        return *major;
    }
    let major = read_jar(&path);
    *cached = Some((path, modified, m.len(), major));
    major
}
fn read_jar(path: &Path) -> Option<u8> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let f = zip.by_name("version.json").ok()?;
    if f.size() > 65536 {
        return None;
    }
    let v: Value = serde_json::from_reader(f.take(65536)).ok()?;
    v["java_version"]
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| SUPPORTED.contains(n))
        .or_else(|| from_mc(txt(&v, "id")))
}
fn java_major(s: &str) -> Option<u8> {
    let s = s.trim_matches('"');
    s.strip_prefix("1.")
        .unwrap_or(s)
        .split(['.', '-', '_', '+'])
        .next()?
        .parse()
        .ok()
}
fn installed(f: &Path) -> Option<u8> {
    let path = f.canonicalize().ok()?;
    let release = path.parent()?.parent()?.join("release");
    let values = props(&fs::read_to_string(release).ok()?);
    java_major(values.get("JAVA_VERSION")?)
}
pub fn choice(n: u8) -> String {
    format!("temurin-{n}")
}
fn local(n: u8) -> Option<PathBuf> {
    let managed = choice(n);
    let mut names = runtime_names();
    names.sort();
    ["auto", "system", &managed]
        .into_iter()
        .chain(
            names
                .iter()
                .map(String::as_str)
                .filter(|s| !["auto", "system", &managed].contains(s)),
        )
        .filter_map(|s| java(s).ok())
        .find(|f| installed(f) == Some(n))
}
impl Pack {
    pub fn recommended(&self) -> Option<u8> {
        let v = inside(&self.dir, "variables.txt")
            .ok()
            .and_then(|f| fs::read_to_string(f).ok())
            .unwrap_or_default();
        if let Some(mc) = props(&v).get("MINECRAFT_VERSION") {
            return from_mc(mc);
        }
        let (loader, _) = self.launch().ok()?;
        if let Some(f) = loader.strip_prefix("Forge ") {
            return from_mc(f.split('-').next()?);
        }
        if let Some(f) = loader.strip_prefix("NeoForge ") {
            let mut pieces = f.split('.');
            return from_mc(&format!("1.{}.{}", pieces.next()?, pieces.next()?));
        }
        jar_version(self)
    }
    pub fn target_java(&self) -> Option<u8> {
        match self.cfg.runtime.as_str() {
            "auto" => self.recommended(),
            s => SUPPORTED.into_iter().find(|n| choice(*n) == s),
        }
    }
    pub fn executable(&self) -> Result<PathBuf> {
        if let Some(n) = self.target_java() {
            if self.cfg.runtime == "auto" {
                return local(n).with_context(|| format!("Требуется Java {n}"));
            }
            let f = java(&choice(n))?;
            ensure!(installed(&f) == Some(n), "Проверь установленную Java {n}");
            return Ok(f);
        }
        java(&self.cfg.runtime).context("Укажи версию Java в настройках профиля")
    }
}

fn trusted(u: &reqwest::Url) -> bool {
    u.scheme() == "https"
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && matches!(
            u.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
fn verify(hash: Hash, expected: &str) -> Result<()> {
    let actual = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    ensure!(
        actual.eq_ignore_ascii_case(expected),
        "Не совпала SHA-256 Java. Установка отменена"
    );
    Ok(())
}
#[derive(Deserialize)]
struct Asset {
    binary: Binary,
}
#[derive(Deserialize)]
struct Binary {
    package: Package,
}
#[derive(Deserialize)]
struct Package {
    link: String,
    size: u64,
    checksum: String,
}

async fn download(n: u8, out: &Path, progress: &impl Fn(String)) -> Result<()> {
    let (os, arch) = match (std::env::consts::OS, std::env::consts::ARCH) {
        (os @ ("windows" | "linux"), "x86_64") => (os, "x64"),
        ("macos", "aarch64") => ("mac", "aarch64"),
        _ => bail!("Автоустановка доступна на Windows и Linux x64, macOS Apple Silicon"),
    };
    let base = format!(
        "https://api.adoptium.net/v3/assets/latest/{n}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    );
    let client = reqwest::Client::builder()
        .user_agent(concat!("Campfire/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(45))
        .timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 5 && trusted(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()?;
    let mut res = client.get(base).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(c) = res.chunk().await? {
        ensure!(
            bytes.len() + c.len() < 1024 * 1024,
            "Неожиданный ответ Adoptium"
        );
        bytes.extend_from_slice(&c);
    }
    let package = serde_json::from_slice::<Vec<Asset>>(&bytes)?
        .into_iter()
        .next()
        .context("Adoptium не вернул пакет Java для этой системы")?
        .binary
        .package;
    let url = reqwest::Url::parse(&package.link)?;
    ensure!(
        trusted(&url)
            && url.host_str() == Some("github.com")
            && url
                .path()
                .starts_with(&format!("/adoptium/temurin{n}-binaries/releases/download/"))
            && url
                .path()
                .ends_with(if cfg!(windows) { ".zip" } else { ".tar.gz" })
            && (1..=MAX_ARCHIVE).contains(&package.size)
            && package.checksum.len() == 64,
        "Неожиданные параметры пакета Temurin"
    );
    let mut res = client.get(url).send().await?.error_for_status()?;
    ensure!(res.status() == 200, "Загрузка Java не разрешена");
    let mut downloaded = 0;
    let mut hash = Hash::new(&SHA256);
    let mut file = fs::File::create_new(out)?;
    let mut last = 0;
    while let Some(chunk) = res.chunk().await? {
        downloaded += chunk.len() as u64;
        ensure!(downloaded <= package.size, "Превышен размер пакета");
        file.write_all(&chunk)?;
        hash.update(&chunk);
        let percent = 100 * downloaded / package.size;
        if percent != last {
            progress(format!("Загрузка Java {n} · {percent}%"));
            last = percent;
        }
    }
    ensure!(downloaded == package.size, "Архив скачан не полностью");
    verify(hash, &package.checksum)?;
    file.sync_all()?;
    Ok(())
}

// The staging directory is empty. Never create links or preserve ownership.
fn put(root: &Path, rel: &Path, directory: bool, src: impl Read, left: &mut u64) -> Result<()> {
    ensure!(
        rel.components()
            .all(|x| matches!(x, std::path::Component::Normal(_)))
            && !rel.to_string_lossy().contains(['\\', ':']),
        "Небезопасный путь в архиве Java"
    );
    let dest = root.join(rel);
    if directory {
        fs::create_dir_all(dest)?;
        return Ok(());
    }
    fs::create_dir_all(dest.parent().context("Нет родительской папки")?)?;
    let mut file = fs::File::create_new(&dest)?;
    let used = std::io::copy(&mut src.take(*left + 1), &mut file)?;
    *left = left
        .checked_sub(used)
        .context("Превышен лимит распаковки")?;
    #[cfg(unix)]
    if rel.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new("bin")) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dest, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
fn extract(archive: &Path, root: &Path, windows: bool) -> Result<PathBuf> {
    let mut left = MAX_TREE;
    let src = BufReader::new(fs::File::open(archive)?);
    if windows {
        let mut zip = zip::ZipArchive::new(src)?;
        ensure!(zip.len() <= 15000, "Слишком много файлов");
        for i in 0..zip.len() {
            let f = zip.by_index(i)?;
            ensure!(!f.is_symlink(), "Ссылка в ZIP");
            let name = PathBuf::from(f.name());
            put(root, &name, f.is_dir(), f, &mut left)?;
        }
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(src));
        let mut copies = vec![];
        for (i, e) in tar.entries()?.enumerate() {
            ensure!(i < 15000, "Слишком много файлов");
            let f = e?;
            let path = f.path()?.into_owned();
            let kind = f.header().entry_type();
            if kind.is_symlink() {
                // Temurin shares license texts between modules. Materialize copies.
                let link = f.link_name()?.context("Пустая ссылка")?.into_owned();
                let legal = path
                    .parent()
                    .and_then(Path::parent)
                    .context("Неверная ссылка")?;
                ensure!(
                    legal.file_name().is_some_and(|s| s == "legal")
                        && (path.components().count() == 4
                            || (path.components().count() == 6
                                && legal.ends_with("Contents/Home/legal"))),
                    "Ссылка вне legal"
                );
                let target = link.strip_prefix("..")?;
                ensure!(
                    target
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                        && legal
                            .components()
                            .all(|c| matches!(c, std::path::Component::Normal(_))),
                    "Недопустимая ссылка"
                );
                copies.push((legal.join(target), path));
            } else {
                ensure!(kind.is_file() || kind.is_dir(), "Необычный тип файла Java");
                put(root, &path, kind.is_dir(), f, &mut left)?;
            }
        }
        for (src, dst) in copies {
            put(
                root,
                &dst,
                false,
                fs::File::open(root.join(src))?,
                &mut left,
            )?;
        }
    }
    let dirs = fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    ensure!(
        dirs.len() == 1 && dirs[0].file_type()?.is_dir(),
        "Неверная структура архива Java"
    );
    let dir = dirs[0].path();
    let home = dir.join("Contents/Home");
    Ok(if home.join("bin/java").is_file() {
        home
    } else {
        dir
    })
}

fn probe(f: &Path, n: u8) -> Result<()> {
    let mut cmd = std::process::Command::new(f);
    for key in [
        "JAVA_TOOL_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "_JAVA_OPTIONS",
        "CLASSPATH",
    ] {
        cmd.env_remove(key);
    }
    let out = hidden(&mut cmd).arg("-version").output()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    ensure!(
        out.status.success() && stderr.split('"').nth(1).and_then(java_major) == Some(n),
        "Java {n} не прошла проверку запуска"
    );
    Ok(())
}
async fn install(n: u8, progress: impl Fn(String)) -> Result<()> {
    ensure!(SUPPORTED.contains(&n), "Выбери Java 8, 17, 21 или 25");
    let base = Path::new("runtimes");
    fs::create_dir_all(base)?;
    let dest = inside(base, choice(n))?;
    if dest.exists() {
        let f = inside(&dest, java_bin())?;
        ensure!(
            installed(&f) == Some(n),
            "Проверь папку runtimes/temurin-{n}. Уже имеющиеся файлы сохранены"
        );
        return probe(&f, n);
    }
    ensure!(
        fs2::available_space(base)? > 1024 * MB,
        "Для установки Java нужен 1 ГБ свободного места"
    );
    let temp = tempfile::Builder::new().prefix(".java-").tempdir_in(base)?;
    let archive = temp.path().join("archive");
    let root = temp.path().join("tree");
    fs::create_dir(&root)?;
    download(n,&archive,&progress).await.context("Не удалось скачать Java с Adoptium. Проверь доступ к Adoptium и GitHub или добавь Java вручную")?;
    progress(format!("Распаковка и проверка Java {n}"));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let dir = extract(&archive, &root, cfg!(windows))?;
        let exe = inside(&dir, java_bin())?;
        ensure!(
            installed(&exe) == Some(n),
            "Пакет содержит другую версию Java"
        );
        probe(&exe, n)?;
        ensure!(!dest.try_exists()?, "Папка Java уже занята");
        fs::rename(dir, dest)?;
        drop(temp);
        Ok(())
    })
    .await??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        for (mc, major) in [
            ("1.16.5", 8),
            ("1.18", 17),
            ("1.20.1", 17),
            ("1.20.4", 17),
            ("1.20.5", 21),
            ("1.21.11", 21),
            ("26.1", 25),
        ] {
            assert_eq!(from_mc(mc), Some(major));
        }
        for v in ["1.17.1", "1.22", "unknown", "26.1-snapshot-1"] {
            assert_eq!(from_mc(v), None)
        }
        assert_eq!(java_major("\"1.8.0_392\""), Some(8));
        assert_eq!(java_major("\"17.0.21.1\""), Some(17));
    }
    #[test]
    fn checksum_and_origin() {
        assert!(
            verify(
                Hash::new(&SHA256),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            )
            .is_ok()
        );
        assert!(verify(Hash::new(&SHA256), &"0".repeat(64)).is_err());
        assert!(trusted(&"https://github.com/adoptium".parse().unwrap()));
        for url in [
            "http://github.com",
            "https://github.com.attacker.invalid",
            "https://127.0.0.1",
            "https://github.com:8080",
        ] {
            assert!(!trusted(&url.parse().unwrap()));
        }
    }
    #[test]
    fn archive_boundaries() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("tree");
        let mut left = 10;
        for path in ["../outside", "/root", "exe:stream", r"..\outside"] {
            assert!(put(&dest, Path::new(path), false, &b"bad"[..], &mut left).is_err());
        }
        assert!(!tmp.path().join("outside").exists());
        put(
            &dest,
            Path::new("jre/bin/java"),
            false,
            &b"abc"[..],
            &mut left,
        )
        .unwrap();
        assert_eq!(left, 7);
        assert!(
            put(
                &dest,
                Path::new("large"),
                false,
                &b"12345678"[..],
                &mut left
            )
            .is_err()
        );
    }
    #[test]
    fn jar_metadata() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(file.reopen().unwrap());
        zip.start_file("version.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"id":"1.20.1","java_version":17}"#)
            .unwrap();
        zip.finish().unwrap();
        assert_eq!(read_jar(file.path()), Some(17));
    }
    #[test]
    fn linux_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("tree");
        let path = tmp.path().join("jre.tar.gz");
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            fs::File::create(&path).unwrap(),
            flate2::Compression::fast(),
        ));
        let mut h = tar::Header::new_gnu();
        h.set_size(4);
        h.set_mode(0o644);
        builder
            .append_data(&mut h, "jre/legal/java.base/LICENSE", &b"text"[..])
            .unwrap();
        h.set_size(0);
        h.set_entry_type(tar::EntryType::Symlink);
        builder
            .append_link(&mut h, "jre/legal/java.rmi/LICENSE", "../java.base/LICENSE")
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();
        let dir = extract(&path, &root, false).unwrap();
        let file = dir.join("legal/java.rmi/LICENSE");
        assert!(!file.is_symlink());
        assert_eq!(fs::read_to_string(file).unwrap(), "text");
    }
    #[test]
    #[ignore = "requires a verified official Temurin Linux x64 JRE archive"]
    fn real_linux_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = extract(
            Path::new(&std::env::var("CAMPFIRE_TEST_TAR").unwrap()),
            tmp.path(),
            false,
        )
        .unwrap();
        assert!(dir.join("bin/java").is_file());
        assert!(dir.join("release").is_file());
    }
}

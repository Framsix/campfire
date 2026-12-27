use super::*;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
fn folder(id: &str) -> Result<PathBuf> {
    ensure!(safe(id), "Проверь профиль");
    let d = inside(Path::new("backups"), id)?;
    fs::create_dir_all(&d)?;
    plain(&d)?;
    Ok(d)
}
#[derive(Serialize)]
pub struct CopyInfo {
    pub name: String,
    pub bytes: u64,
    pub time: u64,
    pub old: bool,
    pub simple: bool,
}
pub fn list(id: &str) -> Result<Vec<CopyInfo>> {
    let mut files = vec![];
    let re = regex::Regex::new(
        r"^(?:(?:manual|auto|before|stop)-[0-9]{8}-[0-9]{6}-[0-9]{3}|k2-[0-9]{13,16}-(manual|auto|stop|before))\.zip$",
    )?;
    scan(&mut files, &folder(id)?, &re, false)?;
    sort(&mut files);
    Ok(files)
}
fn scan(files: &mut Vec<CopyInfo>, dir: &Path, re: &regex::Regex, simple: bool) -> Result<()> {
    for f in fs::read_dir(dir)? {
        let f = f?;
        let Ok(name) = f.file_name().into_string() else {
            continue;
        };
        if !re.is_match(&name) || !f.file_type()?.is_file() {
            continue;
        }
        plain(&f.path())?;
        let m = f.metadata()?;
        files.push(CopyInfo {
            old: !simple && !name.starts_with("k2-"),
            simple,
            bytes: m.len(),
            time: m
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs(),
            name,
        });
    }
    Ok(())
}
fn sort(files: &mut [CopyInfo]) {
    files.sort_by(|x, y| y.time.cmp(&x.time).then(y.name.cmp(&x.name)));
}
// Only the mod's fixed, per-profile directory. Never follow a path supplied in TOML.
fn simple_source(pack: &Pack) -> Result<Option<PathBuf>> {
    let config = inside(&pack.dir, "config/simplebackups-common.toml")?;
    if !config.is_file() || config.metadata()?.len() > 262144 {
        return Ok(None);
    }
    let raw = fs::read_to_string(config)?;
    let opts: std::collections::BTreeMap<_, _> = raw
        .lines()
        .take_while(|line| !line.trim_start().starts_with('['))
        .filter_map(|line| line.split('#').next()?.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect();
    if opts.get("backupType") != Some(&"\"FULL_BACKUPS\"")
        || opts.get("outputPath") != Some(&"\"simplebackups\"")
        || opts.get("createSubDirs") != Some(&"false")
    {
        return Ok(None);
    }
    let dir = inside(&pack.dir, "simplebackups")?;
    Ok(dir.is_dir().then_some(dir))
}
pub fn all(pack: &Pack) -> Result<Vec<CopyInfo>> {
    let mut files = list(&pack.id)?;
    if let Some(dir) = simple_source(pack)? {
        let world = pack.world()?;
        let name = world
            .file_name()
            .and_then(|v| v.to_str())
            .context("Неверное имя мира")?;
        let re = regex::Regex::new(&format!(
            r"^{}_[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}_[0-9]{{2}}-[0-9]{{2}}-[0-9]{{2}}\.zip$",
            regex::escape(name)
        ))?;
        scan(&mut files, &dir, &re, true)?;
        sort(&mut files);
    }
    Ok(files)
}
impl CopyInfo {
    fn path(&self, pack: &Pack) -> Result<PathBuf> {
        let dir = if self.simple {
            simple_source(pack)?.context("Проверь SimpleBackups")?
        } else {
            folder(&pack.id)?
        };
        let file = inside(&dir, &self.name)?;
        let m = file.metadata()?;
        ensure!(
            m.is_file()
                && m.len() == self.bytes
                && m.modified()?
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs()
                    == self.time,
            "Архив изменился"
        );
        Ok(file)
    }
}
fn unpack(path: &Path, dest: Option<&Path>, root: &Path, simple: bool) -> Result<()> {
    plain(path)?;
    let mut archive = ZipArchive::new(fs::File::open(path)?)?;
    let mut level = false;
    let mut regions = false;
    let mut left = if let Some(d) = dest {
        fs2::available_space(d)?.saturating_sub(512 << 20)
    } else {
        u64::MAX
    };
    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        let p = f.enclosed_name().context("Недопустимый путь ZIP")?;
        let rel = p
            .strip_prefix(root)
            .context("ZIP не соответствует папке мира")?;
        // Mod namespaces such as minecraft:overworld are valid Unix filenames.
        // Reject Windows drives/streams on Windows and traversal on all platforms.
        ensure!(
            !f.is_symlink()
                && !f.name().contains('\\')
                && !(cfg!(windows) && f.name().contains(':'))
                && !f
                    .name()
                    .split('/')
                    .any(|s| s == "." || s == ".." || (s.len() == 2 && s.ends_with(':')))
                && rel
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "Недопустимая запись ZIP: {:?}",
            f.name()
        );
        if f.is_dir() {
            continue;
        }
        ensure!(
            f.is_file() && f.size() <= left,
            "Проверь свободное место и структуру ZIP"
        );
        left -= f.size();
        if rel == Path::new("level.dat") {
            level = f.size() > 0
        }
        if rel.starts_with("region")
            && rel.extension().is_some_and(|s| s == "mca")
            && f.size() >= 8192
        {
            regions = true;
        }
        let size = f.size();
        let written = if let Some(d) = dest {
            let target = d.join(rel);
            fs::create_dir_all(target.parent().unwrap())?;
            let mut out = fs::File::create_new(target)?;
            std::io::copy(&mut f.by_ref().take(size.saturating_add(1)), &mut out)?
        } else {
            std::io::copy(&mut f, &mut std::io::sink())?
        };
        ensure!(written == size, "Размер файла в архиве не совпадает");
    }
    ensure!(level, "Нет данных level.dat");
    if simple {
        ensure!(regions, "В архиве SimpleBackups нет регионов обычного мира");
        let level = archive.by_name(&format!("{}/level.dat", root.display()))?;
        let mut gz = flate2::read::GzDecoder::new(level).take(128 << 20);
        let mut first = [0u8; 3];
        gz.read_exact(&mut first)?;
        ensure!(
            first[0] == 10 && std::io::copy(&mut gz, &mut std::io::sink())? > 0 && gz.limit() > 0,
            "Повреждён level.dat"
        );
    }
    Ok(())
}
pub fn create(pack: &Pack, kind: &str) -> Result<String> {
    let w = pack.world()?;
    ensure!(w.join("level.dat").is_file(), "Нет мира с level.dat");
    let d = folder(&pack.id)?;
    let tmp = tempfile::NamedTempFile::new_in(&d)?;
    let mut zip = ZipWriter::new(tmp);
    for item in walkdir::WalkDir::new(&w).follow_links(false) {
        let item = item?;
        let p = item.path();
        plain(p)?;
        if !item.file_type().is_file() {
            continue;
        }
        let rel = p.strip_prefix(&w)?;
        if rel == Path::new("session.lock") {
            continue;
        }
        let name = rel.to_str().context("Имя файла не в UTF-8")?;
        #[cfg(windows)]
        let name = name.replace('\\', "/");
        #[cfg(not(windows))]
        ensure!(
            !name.contains('\\'),
            "Обратная косая черта в имени файла: {name:?}"
        );
        zip.start_file(
            format!("world/{name}"),
            SimpleFileOptions::default().large_file(true),
        )?;
        std::io::copy(&mut fs::File::open(p)?, &mut zip)?;
    }
    let tmp = zip.finish()?;
    tmp.as_file().sync_all()?;
    unpack(tmp.path(), None, Path::new("world"), false)?;
    let name = format!("k2-{}-{kind}.zip", chrono::Utc::now().timestamp_millis());
    tmp.persist_noclobber(d.join(&name))?;
    prune(pack, &name).context("ZIP создан, старые копии не удалось очистить")?;
    Ok(name)
}
fn archive_root(pack: &Pack, entry: &CopyInfo) -> Result<PathBuf> {
    if entry.simple {
        return Ok(PathBuf::from(
            pack.world()?.file_name().context("Нет имени мира")?,
        ));
    }
    Ok(PathBuf::from("world"))
}
fn prune(pack: &Pack, created: &str) -> Result<()> {
    let copies = if pack.cfg.include_simple {
        all(pack)?
    } else {
        list(&pack.id)?
    };
    let eligible: Vec<_> = copies
        .iter()
        .filter(|x| !x.old && x.name != created)
        .collect();
    let retain = pack.cfg.keep.max(1) - 1;
    if eligible.len() <= retain {
        return Ok(());
    }
    let (keep, remove) = eligible.split_at(retain);
    if remove.iter().any(|x| x.simple) {
        // Do not rotate external backups in favour of partial or corrupt archives.
        for item in keep {
            unpack(
                &item.path(pack)?,
                None,
                &archive_root(pack, item)?,
                item.simple,
            )?;
        }
    }
    for item in remove.iter().rev() {
        fs::remove_file(item.path(pack)?)?;
    }
    Ok(())
}
pub fn restore(p: &Pack, name: &str) -> Result<String> {
    let entry = all(p)?
        .into_iter()
        .find(|c| c.name == name)
        .context("Копия не найдена")?;
    let w = p.world()?;
    let stage = tempfile::tempdir_in(&p.dir)?;
    let new = stage.path().join("new");
    fs::create_dir(&new)?;
    unpack(
        &entry.path(p)?,
        Some(&new),
        &archive_root(p, &entry)?,
        entry.simple,
    )?;
    entry.path(p)?;
    if entry.simple {
        // Keep this directory outside TempDir cleanup, even if a rename fails.
        let keep = if w.exists() {
            let saved = tempfile::Builder::new()
                .prefix("campfire-before-restore-")
                .tempdir_in(&p.dir)?;
            let old = saved.path().join("world");
            let parent = saved.keep();
            fs::rename(&w, &old)?;
            Some((parent, old))
        } else {
            None
        };
        if let Err(e) = fs::rename(&new, &w) {
            if let Some((_, old)) = &keep {
                fs::rename(old, &w).with_context(|| format!("Прежний мир в {}", old.display()))?;
            }
            return Err(e.into());
        }
        let kept = keep
            .map(|(_, old)| format!(" · Прежний мир в {}", old.display()))
            .unwrap_or_default();
        return Ok(format!("Восстановлен {name}{kept}"));
    }
    let old = stage.path().join("old");
    let existed = w.exists();
    if existed {
        create(p, "before")?;
        fs::rename(&w, &old)?
    }
    if let Err(e) = fs::rename(&new, &w) {
        if existed && fs::rename(&old, &w).is_err() {
            let keep = stage.keep();
            bail!("Резервный мир сохранён в {}", keep.display())
        }
        return Err(e.into());
    }
    Ok(format!("Восстановлен {name}"))
}

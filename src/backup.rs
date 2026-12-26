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
}
pub fn list(id: &str) -> Result<Vec<CopyInfo>> {
    let mut files = vec![];
    let re = regex::Regex::new(
        r"^(?:(?:manual|auto|before|stop)-[0-9]{8}-[0-9]{6}-[0-9]{3}|k2-[0-9]{13,16}-(manual|auto|stop|before))\.zip$",
    )?;
    for f in fs::read_dir(folder(id)?)? {
        let f = f?;
        let name = f.file_name().to_string_lossy().to_string();
        if !re.is_match(&name) || !f.file_type()?.is_file() {
            continue;
        }
        plain(&f.path())?;
        let m = f.metadata()?;
        files.push(CopyInfo {
            old: !name.starts_with("k2-"),
            bytes: m.len(),
            time: m
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs(),
            name,
        });
    }
    files.sort_by(|x, y| y.name.cmp(&x.name));
    files.sort_by_key(|x| (x.old, std::cmp::Reverse(x.time)));
    Ok(files)
}
fn unpack(path: &Path, dest: Option<&Path>) -> Result<()> {
    plain(path)?;
    let mut archive = ZipArchive::new(fs::File::open(path)?)?;
    let mut level = false;
    let mut left = if let Some(d) = dest {
        fs2::available_space(d)?.saturating_sub(512 << 20)
    } else {
        u64::MAX
    };
    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        let p = f.enclosed_name().context("Недопустимый путь ZIP")?;
        let rel = p.strip_prefix("world")?;
        ensure!(
            !f.is_symlink()
                && !f.name().contains(['\\', ':'])
                && rel
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "Недопустимая запись ZIP"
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
        let name = rel
            .to_str()
            .context("Имя файла не в UTF-8")?
            .replace('\\', "/");
        zip.start_file(
            format!("world/{name}"),
            SimpleFileOptions::default().large_file(true),
        )?;
        std::io::copy(&mut fs::File::open(p)?, &mut zip)?;
    }
    let tmp = zip.finish()?;
    tmp.as_file().sync_all()?;
    unpack(tmp.path(), None)?;
    let name = format!("k2-{}-{kind}.zip", chrono::Utc::now().timestamp_millis());
    tmp.persist_noclobber(d.join(&name))?;
    for f in list(&pack.id)?
        .into_iter()
        .filter(|x| !x.old && x.name != name)
        .skip(pack.cfg.keep.max(1) - 1)
    {
        fs::remove_file(d.join(f.name))?
    }
    Ok(name)
}
pub fn restore(p: &Pack, name: &str) -> Result<()> {
    ensure!(
        list(&p.id)?.iter().any(|c| c.name == name),
        "Копия не найдена"
    );
    let w = p.world()?;
    let stage = tempfile::tempdir_in(&p.dir)?;
    let new = stage.path().join("new");
    fs::create_dir(&new)?;
    unpack(&folder(&p.id)?.join(name), Some(&new))?;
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
    Ok(())
}

use super::*;

// Leave both inputs untouched. The only commit point for gameplay is selected.txt.
const PLAYER_FILES: [&str; 5] = [
    "ops.json",
    "whitelist.json",
    "banned-players.json",
    "banned-ips.json",
    "usercache.json",
];
fn prior(id: &str) -> PathBuf {
    Path::new("data/v2").join(format!("prior-{id}.json"))
}
pub fn previous(id: &str) -> Option<String> {
    let s: String = read(&prior(id)).ok()?;
    safe(&s).then_some(s)
}
fn tree(from: &Path, to: &Path, template: bool, world: &str) -> Result<()> {
    plain(from)?;
    ensure!(from.is_dir(), "Нет папки для переноса");
    for e in walkdir::WalkDir::new(from).follow_links(false).min_depth(1) {
        let e = e?;
        plain(e.path())?;
        let rel = e.path().strip_prefix(from)?;
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        if template {
            ensure!(name != "level.dat", "В новой сборке уже есть мир");
            if e.depth() == 1 {
                ensure!(
                    name != world.to_lowercase(),
                    "В новой сборке уже есть папка мира"
                );
                if PLAYER_FILES.contains(&name.as_str())
                    || matches!(name.as_str(), "server.properties" | "eula.txt")
                {
                    continue;
                }
            }
        }
        let target = to.join(rel);
        if e.file_type().is_dir() {
            fs::create_dir(target)?;
            continue;
        }
        if name == "session.lock" {
            continue;
        }
        ensure!(e.file_type().is_file(), "Необычный тип файла");
        let mut f = fs::File::create_new(&target)?;
        std::io::copy(&mut fs::File::open(e.path())?, &mut f)?;
    }
    Ok(())
}
fn check_pack(old: &Pack, new: &Pack) -> Result<()> {
    ensure!(
        old.id != new.id && old.world()?.join("level.dat").is_file(),
        "Нужен существующий мир и другая папка сборки"
    );
    let family = |p: &Pack| -> Result<String> {
        Ok(p.launch()?.0.split_whitespace().next().unwrap_or("").into())
    };
    ensure!(
        family(old)? == family(new)?,
        "Загрузчики отличаются. Выбери обновление той же сборки"
    );
    let mc = |p: &Pack| -> Result<Option<String>> {
        let vars = inside(&p.dir, "variables.txt")?;
        if vars.exists() {
            if let Some(s) = props(&fs::read_to_string(vars)?).get("MINECRAFT_VERSION") {
                return Ok(Some(s.trim_matches('"').into()));
            }
        }
        Ok(p.launch()?
            .0
            .strip_prefix("Forge ")
            .and_then(|v| v.split_once('-'))
            .map(|(v, _)| v.into()))
    };
    if let (Some(a), Some(b)) = (mc(old)?, mc(new)?) {
        ensure!(a == b, "Версии Minecraft отличаются ({a} и {b})")
    }
    ensure!(!new.world()?.exists(), "Нужна свежая папка без мира");
    ensure!(
        old.p.get("server-ip").is_some_and(|s| s == "127.0.0.1"),
        "Сохрани параметры игры перед переносом"
    );
    Ok(())
}
fn size(root: &Path) -> Result<u64> {
    let mut total = 0u64;
    for item in walkdir::WalkDir::new(root).follow_links(false) {
        let e = item?;
        plain(e.path())?;
        total = total.saturating_add(e.metadata()?.len());
    }
    Ok(total)
}
fn create(a: &App, old: &Pack, candidate: &str, name: &str) -> Result<()> {
    let new = Pack::open(candidate)?;
    check_pack(old, &new)?;
    ensure!(
        safe(name) && name.len() <= 90,
        "Укажи новое короткое имя папки"
    );
    let dest = inside(Path::new("servers"), name)?;
    let cfg = inside(Path::new("data/v2"), format!("profile-{name}.json"))?;
    ensure!(
        !dest.try_exists()?
            && !cfg.try_exists()?
            && !prior(name).try_exists()?
            && !Path::new("backups").join(name).try_exists()?
            && !Path::new("data")
                .join(format!("{name}.json"))
                .try_exists()?,
        "Это имя уже занято"
    );
    let world = old.world()?;
    let level = world
        .file_name()
        .unwrap()
        .to_str()
        .context("Проверь имя мира")?;
    let required = size(&new.dir)?
        .saturating_add(size(&world)?.saturating_mul(2))
        .saturating_add(1 << 30);
    ensure!(
        fs2::available_space("servers")? > required,
        "Недостаточно места для копии сборки, мира и резервного ZIP. Нужно около {:.1} ГБ",
        required as f64 / 1073741824.
    );
    let stage = tempfile::Builder::new()
        .prefix(".upgrade-")
        .tempdir_in("servers")?;
    tree(&new.dir, stage.path(), true, level)?;
    let target = stage.path().join(level);
    fs::create_dir(&target)?;
    tree(&world, &target, false, level)?;
    for file in PLAYER_FILES
        .iter()
        .copied()
        .chain(["server.properties", "eula.txt"])
    {
        let input = inside(&old.dir, file)?;
        if input.is_file() {
            fs::copy(input, stage.path().join(file))?;
        }
    }
    let mut profile = old.cfg.clone();
    profile.name = name.into();
    profile.entry = new.cfg.entry;
    let staged = Pack {
        id: name.into(),
        dir: stage.path().into(),
        cfg: profile,
        text: old.text.clone(),
        p: old.p.clone(),
    };
    staged.launch()?;
    ensure!(
        staged.world()?.join("level.dat").is_file(),
        "Не удалось перенести мир"
    );
    ensure!(
        fs2::available_space(stage.path())? > 1024 * 1024 * 1024,
        "Оставь 1 ГБ свободного места"
    );
    backup::create(old, "before", |message| a.record(message))?;
    ensure!(!dest.try_exists()?, "Папка уже занята");
    fs::rename(stage.path(), &dest).context("Не удалось создать профиль")?;
    store(&cfg, &staged.cfg)?;
    store(&prior(name), &old.id)?;
    Ok(())
}
pub fn run(a: &App, p: &Pack, v: &Value) -> Result<()> {
    let rollback = txt(v, "op") == "revertPack";
    let name = if rollback {
        previous(&p.id).context("Нет предыдущего профиля")?
    } else {
        txt(v, "name").to_owned()
    };
    {
        let mut r = a.run.lock().unwrap();
        r.idle()?;
        ensure!(
            !r.updates.queued
                && !Path::new("data/game.pid").exists()
                && !Path::new("data/v2/game.pid").exists(),
            "Проверь запущенную Java и ожидающие обновления панели"
        );
        r.busy = if rollback {
            "Возврат к предыдущему профилю"
        } else {
            "Копирование сборки и мира"
        }
        .into();
        r.error.clear();
    }
    let result = (|| -> Result<()> {
        if rollback {
            let original = Pack::open(&name)?;
            original.launch()?;
            ensure!(
                original.world()?.join("level.dat").is_file(),
                "В старой сборке нет мира"
            );
        } else {
            create(a, p, txt(v, "candidate"), &name)?
        }
        select(a, &name)
    })();
    a.run.lock().unwrap().busy.clear();
    result
}
pub fn select(a: &App, id: &str) -> Result<()> {
    ensure!(profiles().iter().any(|x| x == id), "Нет такого профиля");
    Pack::open(id)?;
    atomic(Path::new("data/v2/selected.txt"), id)?;
    let mut r = a.run.lock().unwrap();
    r.id = id.into();
    r.lines.clear();
    r.error.clear();
    r.tps = None;
    r.mspt = None;
    r.heap.clear();
    r.jvm = Value::Null;
    r.started = 0;
    r.crashes = 0;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_template_world() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join("level.dat"), "save").unwrap();
        assert!(tree(src.path(), dst.path(), true, "world").is_err());
        assert!(!dst.path().join("level.dat").exists());
    }
}

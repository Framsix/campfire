use super::*;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::Instant;
const STEP: Duration = Duration::from_millis(150);

#[derive(Serialize, Deserialize)]
pub struct Plan {
    client: bool,
    headless: bool,
    admin: bool,
    version: String,
}
fn argument(a: &str) -> bool {
    std::env::args().any(|s| s == a)
}
fn launch(exe: &Path, plan: &Plan) -> Command {
    let mut c = Command::new(exe);
    hidden(&mut c);
    if plan.client {
        c.arg("--client");
    }
    if plan.headless {
        c.arg("--headless");
    }
    if managed() {
        c.arg("--managed-worker");
    }
    c
}
fn managed() -> bool {
    cfg!(unix) && std::env::var_os("INVOCATION_ID").is_some()
}
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o755))?;
    }
    tmp.as_file().sync_all()?;
    let started = Instant::now();
    loop {
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(e) if cfg!(windows) && started.elapsed() < Duration::from_secs(12) => {
                tmp = e.file;
                sleep(STEP)
            }
            Err(e) => return Err(e.error.into()),
        }
    }
}
pub(super) fn stage(app: &Arc<App>, v: &str, channel: Channel, admin: bool) -> Result<()> {
    let client = app.client;
    let bytes = cached(client, v, channel)?;
    let path = std::env::current_exe()?;
    let base = path.parent().unwrap();
    ensure!(
        fs2::available_space(base)? > 200 * 1024 * 1024,
        "Недостаточно места для отката"
    );
    let probe =
        tempfile::NamedTempFile::new_in(base).context("Нет права записи рядом с программой")?;
    drop(probe);
    ensure!(!bytes.is_empty(), "Пустой файл");
    let plan = Plan {
        client,
        headless: argument("--headless"),
        admin,
        version: v.into(),
    };
    store(&dir(client)?.join("pending.json"), &plan)?;
    Ok(())
}
fn application_lock(client: bool) -> Result<fs::File> {
    let f = fs::OpenOptions::new().write(true).open(if client {
        "data/v2/client.lock"
    } else {
        "data/host.lock"
    })?;
    fs2::FileExt::try_lock_exclusive(&f).context("Панель уже запущена")?;
    Ok(f)
}
fn report(folder: &Path, version: &str, message: String, failed: bool) -> Result<()> {
    store(
        &folder.join("result.json"),
        &Outcome {
            message,
            blocked: if failed {
                version.to_owned()
            } else {
                String::new()
            },
        },
    )
}
// The trial process cannot launch a game until the watchdog acknowledges readiness.
fn trial(target: &Path, p: &Plan, folder: &Path) -> Result<Child> {
    let nonce = net::token();
    let mut c = launch(target, p);
    c.arg("--trial").env("CAMPFIRE_TRIAL", &nonce);
    if p.admin {
        c.arg("--require-admin");
    }
    let mut child = c.spawn().context("Не удалось запустить новую версию")?;
    let check = (|| -> Result<()> {
        let start = Instant::now();
        let mut ready = None;
        while start.elapsed() < Duration::from_secs(40) {
            ensure!(
                child.try_wait()?.is_none(),
                "Новая версия завершилась при запуске"
            );
            if let Some(t) = ready {
                if Instant::now().duration_since(t) > Duration::from_secs(1) {
                    atomic(&folder.join("accepted"), &nonce)?;
                    return Ok(());
                }
            } else if fs::read_to_string(folder.join("ready")).ok()
                == Some(format!("{} {}", nonce, p.version))
            {
                ready = Some(Instant::now())
            }
            sleep(STEP);
        }
        bail!("Новая панель не подтвердила запуск")
    })();
    if let Err(e) = check {
        if child.try_wait()?.is_none() {
            child.kill()?;
        }
        child.wait()?;
        return Err(e);
    }
    Ok(child)
}
fn swap(target: &Path, plan: &Plan, folder: &Path, previous: &[u8]) -> Result<Child> {
    let before = application_lock(plan.client)?;
    let settings: Settings = read(&folder.join("settings.json")).unwrap_or_default();
    let binary = cached(plan.client, &plan.version, settings.channel)?;
    ensure!(
        fs::read(target)? == previous,
        "Версия программы на диске изменилась"
    );
    atomic(&folder.join("previous.bin"), previous)?;
    replace(target, &binary).context("Не удалось заменить программу")?;
    drop(before);
    let child = trial(target, plan, folder)?;
    let _ = report(
        folder,
        &plan.version,
        format!("Установлена версия {}", plan.version),
        false,
    );
    for f in ["package", "update.json.sig", "update.json", "pending.json"] {
        let _ = fs::remove_file(folder.join(f));
    }
    Ok(child)
}
fn perform(target: &Path, client: bool) -> Result<()> {
    let folder = dir(client)?;
    let p: Plan = read(&folder.join("pending.json"))?;
    ensure!(client == p.client, "Роль не совпала");
    let previous = fs::read(std::env::current_exe()?)?;
    ensure!(fs::read(target)? == previous, "Программа изменилась");
    let mut child = match swap(target, &p, &folder, &previous) {
        Ok(child) => child,
        Err(e) => {
            let guard = application_lock(client)?;
            if fs::read(target)? != previous {
                let saved = bounded(&folder, "previous.bin", LIMIT)?;
                ensure!(saved == previous, "Неверная копия для отката");
                replace(target, &saved).context("Ошибка отката")?;
            }
            let _ = report(
                &folder,
                &p.version,
                format!(
                    "Обновление {} отменено. Восстановлена версия {VERSION}. {e:#}",
                    p.version
                ),
                true,
            );
            drop(guard);
            launch(target, &p).spawn()?
        }
    };
    #[cfg(unix)]
    if managed() {
        use std::os::unix::process::CommandExt;
        // Remain the service main PID. Replace this watchdog on the next upgrade.
        let status = child.wait()?;
        if status.code() == Some(42) {
            let mut c = Command::new(target);
            c.arg("--campfire-apply");
            if client {
                c.arg("--client");
            }
            return Err(c.exec().into());
        }
        std::process::exit(status.code().unwrap_or(1));
    }
    #[cfg(windows)]
    let _ = &mut child;
    Ok(())
}
pub fn helper() -> Result<bool> {
    if !argument("--campfire-apply") {
        return Ok(false);
    }
    let exe = std::env::current_exe()?;
    let base = exe.parent().unwrap();
    std::env::set_current_dir(base)?;
    let client = argument("--client");
    #[cfg(windows)]
    let target = {
        ensure!(
            exe.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".campfire-helper-"),
            "Неверное имя обновлятора"
        );
        let name = std::env::var_os("CAMPFIRE_TARGET").context("Отсутствует имя программы")?;
        let path = Path::new(&name);
        ensure!(
            path.file_name() == Some(name.as_os_str()),
            "Недопустимый путь"
        );
        inside(base, path)?
    };
    #[cfg(unix)]
    let target = exe.clone();
    perform(&target, client)?;
    Ok(true)
}
pub fn finish(client: bool) -> Result<()> {
    let target = std::env::current_exe()?;
    if managed() && argument("--managed-worker") {
        std::process::exit(42)
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new(target);
        cmd.arg("--campfire-apply");
        if client {
            cmd.arg("--client");
        }
        Err(cmd.exec().into())
    }
    #[cfg(windows)]
    {
        let folder = dir(client)?;
        let mut tmp = tempfile::Builder::new()
            .prefix(".campfire-helper-")
            .suffix(".exe")
            .tempfile_in(target.parent().unwrap())?;
        std::io::copy(&mut fs::File::open(&target)?, &mut tmp)?;
        tmp.as_file().sync_all()?;
        let (_, helper) = tmp.keep()?;
        atomic(
            &folder.join("helper.txt"),
            helper.file_name().unwrap().to_string_lossy().as_bytes(),
        )?;
        let mut c = Command::new(&helper);
        hidden(&mut c)
            .arg("--campfire-apply")
            .env("CAMPFIRE_TARGET", target.file_name().unwrap());
        if client {
            c.arg("--client");
        }
        c.spawn()?;
        Ok(())
    }
}
pub async fn confirm(app: Arc<App>, local: String, url: String, headless: bool) -> Result<()> {
    if argument("--trial") {
        let folder = dir(app.client)?;
        let nonce = std::env::var("CAMPFIRE_TRIAL")?;
        let h = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()?;
        let start = Instant::now();
        loop {
            ensure!(
                start.elapsed() < Duration::from_secs(30),
                "Панель не прошла проверку запуска"
            );
            let admin = !argument("--require-admin") || !app.run.lock().unwrap().admin.is_empty();
            if admin
                && h.get(format!("http://{local}/"))
                    .send()
                    .await
                    .is_ok_and(|r| r.status() == 200)
            {
                break;
            }
            tokio::time::sleep(STEP).await;
        }
        atomic(&folder.join("ready"), format!("{nonce} {VERSION}"))?;
        while fs::read_to_string(folder.join("accepted")).ok().as_ref() != Some(&nonce) {
            ensure!(
                start.elapsed() < Duration::from_secs(38),
                "Обновлятор не ответил"
            );
            tokio::time::sleep(STEP).await;
        }
        for f in ["ready", "accepted"] {
            let _ = fs::remove_file(folder.join(f));
        }
        let mut r = app.run.lock().unwrap();
        r.updates.trial = false;
        r.updates.result = Outcome {
            message: format!("Установлена версия {VERSION}"),
            blocked: String::new(),
        };
    }
    if !headless {
        let _ = open::that_detached(url);
    }
    #[cfg(windows)]
    if let Ok(folder) = dir(app.client)
        && let Ok(name) = fs::read_to_string(folder.join("helper.txt"))
        && name.starts_with(".campfire-helper-")
        && name.ends_with(".exe")
        && Path::new(&name).file_name() == Some(name.as_ref())
    {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if fs::remove_file(&name).is_ok() {
            let _ = fs::remove_file(folder.join("helper.txt"));
        }
    }
    schedule(app);
    Ok(())
}

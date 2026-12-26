use super::*;
const LIMIT: usize = 256 * 1024;
fn allowed(name: &str) -> bool {
    name.split('/').all(safe)
        && matches!(
            name.rsplit('.').next(),
            Some(
                "json"
                    | "json5"
                    | "jsonc"
                    | "properties"
                    | "toml"
                    | "yml"
                    | "yaml"
                    | "cfg"
                    | "conf"
                    | "ini"
                    | "snbt"
            )
        )
}
fn roots(p: &Pack) -> Result<Vec<String>> {
    let world = p.world()?;
    Ok(vec![
        "config".into(),
        "defaultconfigs".into(),
        format!(
            "{}/serverconfig",
            world.file_name().unwrap().to_string_lossy()
        ),
    ])
}
fn digest(data: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, data)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn contents(file: &Path) -> Result<String> {
    plain(file)?;
    ensure!(
        file.is_file() && file.metadata()?.len() <= LIMIT as u64,
        "Только файлы до 256 КБ"
    );
    let mut text = String::new();
    fs::File::open(file)?
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut text)
        .context("Нужен файл UTF-8")?;
    ensure!(
        !text.contains('\0') && text.len() <= LIMIT,
        "Не текстовый файл"
    );
    Ok(text)
}
pub fn list(p: &Pack) -> Result<Value> {
    let mut files = vec![];
    for root in roots(p)? {
        let path = inside(&p.dir, &root)?;
        if !path.is_dir() {
            continue;
        }
        for e in walkdir::WalkDir::new(&path)
            .max_depth(10)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| plain(e.path()).is_ok())
            .flatten()
        {
            if !e.file_type().is_file() || e.metadata()?.len() > LIMIT as u64 {
                continue;
            }
            let Some(name) = e.path().strip_prefix(&p.dir)?.to_str() else {
                continue;
            };
            let name = name.replace(std::path::MAIN_SEPARATOR, "/");
            if allowed(&name) {
                files.push(name)
            }
            ensure!(files.len() <= 5000, "В профиле больше 5000 конфигов")
        }
    }
    files.sort();
    Ok(json!(files))
}
pub fn edit(p: &Pack, v: &Value) -> Result<Value> {
    let name = txt(v, "path");
    ensure!(
        name.len() <= 1024
            && allowed(name)
            && roots(p)?.iter().any(|r| name.starts_with(&format!("{r}/"))),
        "Разрешены только конфиги активной сборки"
    );
    let path = inside(&p.dir, name)?;
    let old = contents(&path)?;
    let stamp = digest(old.as_bytes());
    let key = digest(format!("{}/{}", p.id, name).as_bytes());
    let backup = inside(Path::new("data/v2"), format!("edit-{key}.prev"))?;
    let result = |text: &str| json!({"text":text,"revision":digest(text.as_bytes()),"previous":backup.is_file()});
    if txt(v, "op") == "fileRead" {
        return Ok(result(&old));
    }
    ensure!(
        txt(v, "revision") == stamp,
        "Файл изменился на диске. Открой его заново"
    );
    let mut new = if txt(v, "op") == "fileUndo" {
        contents(&backup).context("Нет предыдущей версии")?
    } else {
        let text = v["text"].as_str().context("Нет текста")?;
        ensure!(
            !text.contains('\0') && text.len() <= LIMIT,
            "Проверь размер и содержимое"
        );
        if name.ends_with(".json") {
            serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
                .context("Ошибка JSON")?;
        }
        let text = text.replace("\r\n", "\n");
        if old.contains("\r\n") {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    };
    if txt(v, "op") == "fileSave" && old.starts_with('\u{feff}') && !new.starts_with('\u{feff}') {
        new.insert(0, '\u{feff}')
    }
    ensure!(new.len() <= LIMIT, "Файл больше 256 КБ");
    if new != old {
        atomic(&backup, &old)?;
        atomic(&path, &new)?;
    }
    Ok(result(&new))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        for name in [
            "config/../server.properties",
            "config/test.jar",
            "config/../../data/pc.key",
            "config/x:alt.json",
            "config/CON.toml",
            r"config/a\b.json",
            "config/.secret.yml",
        ] {
            assert!(!allowed(name))
        }
        assert!(allowed("config/mymod/test-client.json5"))
    }
}

use super::*;
use std::io::{Seek, SeekFrom};
fn analyze(text: &str) -> Value {
    let lines: Vec<_> = text
        .lines()
        .filter(|l| !l.contains(" [Server thread/INFO]") && !l.contains(" [CHAT]"))
        .collect();
    let rules: &[(&[&str], &str, &str)] = &[
        (
            &[
                "unable to create native thread",
                "native memory allocation",
                "could not reserve enough space",
            ],
            "Не хватает памяти вне heap",
            "Проверь доступную RAM и подкачку. Уменьши Xmx и закрой лишние процессы.",
        ),
        (
            &[
                "outofmemoryerror: java heap space",
                "gc overhead limit exceeded",
            ],
            "Переполнен heap Java",
            "Сравни heap после GC с Xmx и проверь запас RAM. Снизь дальность симуляции, затем проверь моды.",
        ),
        (
            &["no space left on device", "not enough space on the disk"],
            "Закончился диск",
            "Освободи место и проверь последнюю резервную копию.",
        ),
        (
            &[
                "unsupportedclassversionerror",
                "unsupported class file major version",
            ],
            "Несовместимая версия Java или загрузчика",
            "Сверь требования сборки и версии Java в настройках. Проверь версию загрузчика.",
        ),
        (
            &[
                "failed to bind to port",
                "address already in use",
                "bindexception",
            ],
            "Порт недоступен",
            "Проверь порт в «Мир и сервер» и нет ли второго процесса сервера.",
        ),
        (
            &[
                "missing or unsupported mandatory dependencies",
                "missing mandatory dependencies",
                "requires version",
                "incompatible mods found",
                "missing dependency",
            ],
            "Не совпадают зависимости модов",
            "Сверь названия модов и требуемые версии с исходным Server Pack.",
        ),
        (
            &[
                "invalid dist dedicated_server",
                "attempted to load class net/minecraft/client",
            ],
            "Похоже на клиентский мод",
            "Сверь серверную папку mods с оригиналом сборки.",
        ),
        (
            &[
                "mixinapplyerror",
                "mixintransformererror",
                "mixin apply failed",
                "injectionerror",
            ],
            "Ошибка применения Mixin",
            "Сверь версии модов, указанных в строке ошибки, и загрузчика.",
        ),
        (
            &["a single server tick took", "serverhangwatchdog"],
            "Watchdog остановил зависший сервер",
            "Проверь MSPT, GC и стек Server thread в отчёте.",
        ),
        (
            &["failed to load registries", "missing mappings"],
            "Не удалось загрузить реестры",
            "Сохрани мир и проверь, какие моды или датапаки изменились перед сбоем.",
        ),
        (
            &["accessdeniedexception", "permission denied"],
            "Нет доступа к файлу",
            "Проверь права на папку сборки и блокировку файла другим процессом.",
        ),
        (
            &[
                "caused by:",
                "fatal]",
                "exception in thread",
                "failure message:",
            ],
            "Есть исключение",
            "Проверь самую глубокую причину Caused by и исходный отчёт. Одной строки недостаточно для точного вывода.",
        ),
    ];
    let lower: Vec<_> = lines.iter().map(|l| l.to_ascii_lowercase()).collect();
    for (needles, title, hint) in rules {
        if let Some(i) = lower
            .iter()
            .rposition(|l| needles.iter().any(|needle| l.contains(needle)))
        {
            let mut evidence = vec![lines[i].trim()];
            for l in lines.iter().rev() {
                let line = l.trim();
                if evidence.len() == 4 {
                    break;
                }
                if [
                    "Mod File:",
                    "Failure message:",
                    "Caused by:",
                    "Suspected Mods:",
                    "Mod ID:",
                ]
                .iter()
                .any(|p| line.starts_with(p))
                    && !evidence.contains(&line)
                {
                    evidence.push(line)
                }
            }
            return json!({"title":title,"hint":hint,"evidence":evidence.iter().map(|s|s.chars().take(360).collect::<String>()).collect::<Vec<_>>()});
        }
    }
    json!({"title":"Явной причины не найдено","hint":"Проверь последние строки консоли и логи до остановки. При завершении процесса системой отчёта может не быть.","evidence":[]})
}
pub fn inspect(p: &Pack, v: &Value, app: &App) -> Result<Value> {
    let folder = inside(&p.dir, "crash-reports")?;
    let mut files = vec![];
    if folder.is_dir() {
        for e in fs::read_dir(folder)?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if safe(&name)
                && name.starts_with("crash-")
                && name.ends_with(".txt")
                && e.file_type()?.is_file()
                && plain(&e.path()).is_ok()
            {
                files.push((e.metadata()?.modified()?, name));
            }
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(20);
    let mut names: Vec<String> = files
        .into_iter()
        .map(|(_, n)| format!("crash-reports/{n}"))
        .collect();
    if inside(&p.dir, "logs/latest.log")?.is_file() {
        names.push("logs/latest.log".into())
    }
    names.push("Консоль".into());
    let file = v["source"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&names[0]);
    ensure!(names.iter().any(|s| s == file), "Отчёт не найден");
    let mut stamp = None;
    let text = if file == "Консоль" {
        app.run
            .lock()
            .unwrap()
            .lines
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        let mut f = fs::File::open(inside(&p.dir, file)?)?;
        let meta = f.metadata()?;
        stamp = meta
            .modified()
            .ok()
            .and_then(|d| d.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        const LIMIT: u64 = 512 * 1024;
        if file == "logs/latest.log" {
            f.seek(SeekFrom::Start(meta.len().saturating_sub(LIMIT)))?;
        }
        let mut b = vec![];
        f.take(LIMIT).read_to_end(&mut b)?;
        String::from_utf8_lossy(&b).into_owned()
    };
    Ok(json!({"files":names,"source":file,"time":stamp,"result":analyze(&text)}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cause() {
        assert_eq!(
            analyze("Caused by: X\njava.lang.OutOfMemoryError: Java heap space")["title"],
            "Переполнен heap Java"
        );
        assert_eq!(
            analyze(" [Server thread/INFO] [x]: <Alex> Address already in use")["evidence"],
            json!([])
        );
        assert_eq!(
            analyze("Mod File: test.jar\nFailure message: MixinApplyError")["evidence"][1],
            "Mod File: test.jar"
        );
    }
}

# Сборка Campfire

[Установка готовой версии](../README.md) · [Настройка сервера](setup.md)

Для разработки нужны Rust stable с поддержкой edition 2024, нативный C-компилятор, Node.js 24 и npm. На Windows подойдёт Visual Studio Build Tools с компонентами C++ и Windows SDK. Для Linux установи стандартные инструменты сборки, включая GCC. SQLite собирается из исходников.

## Собрать на своей ОС

Для сборки нужен JDK 17 или 21 с `javac` и `jar` в PATH. Команда `npm run build` собирает панель и Java-агент с целевой версией Java 8. Rust встраивает оба результата в программу. На сервере достаточно JRE с модулями управления JVM и java.instrument.

В корне репозитория запусти

```sh
npm ci --ignore-scripts
npm run build
cargo test --locked --release
cargo build --locked --release
```

Сначала Vite создаёт `dist/index.html`, `dist/app.js` и `dist/app.css`. Rust встраивает эти файлы, локальный шрифт и графику в бинарник. Шрифт и пейзаж отдаёт сам Rust по путям `/golos.ttf` и `/landscape.svg`. При их упоминании в предупреждениях Vite ничего дополнительно скачивать не требуется.

| Результат | Как запустить |
| --- | --- |
| `target/release/koster.exe` | Для Windows-сервера скопируй как `Campfire.exe` в отдельную папку |
| Тот же Windows-бинарник | Для клиента назови копию `Campfire-PC.exe` или передай `--client` |
| `target/release/koster` | Для сервера Linux или macOS скопируй как `campfire` и запусти `./campfire` |

Каталог приложения определяется по расположению бинарника. Параметр `--headless` отключает автоматическое открытие браузера. Привязка клиента выполняется локально на сервере.

## Устройство проекта

- `src/control.rs` — запуск, локальный API панели и взаимодействие клиента с сервером.
- `src/net.rs` — HTTPS для управления, проверка ключа, игровые подключения по LAN и Tailscale.
- `src/game.rs` — запуск JVM, консоль, мониторинг и SQLite. История во время игры пишется каждые 10 секунд и сохраняется 7 дней.
- `src/profile.rs` — поиск серверных папок, Java и загрузчиков.
- `src/runtime.rs` — подбор Java, загрузка Eclipse Temurin, проверка SHA-256 и распаковка.
- `src/update.rs` — каналы SemVer, загрузка и проверка манифеста, очередь установки. В `src/update/apply.rs` находятся замена бинарника, проверка запуска и откат.
- `src/backup.rs` — резервное копирование, проверка ZIP и восстановление.
- `src/mods.rs` — выборочные настройки ServerCore Forge 1.5.2 и In Control! 9.5.0. На чтение доступны команды Spark и Chunky.
- `ui/` — React, TypeScript, ECharts и локальные ресурсы.

## Проверка интерфейса в Windows

Установи JDK 17 или новее и Chrome. Выполни в PowerShell после основной сборки

```powershell
npm install --no-save --ignore-scripts playwright-core
$env:TEMP_K2 = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))).FullName
$env:CHROME = "C:\Program Files\Google\Chrome\Application\chrome.exe"
$env:KOSTER_BUILD = (Resolve-Path target/release/koster.exe).Path
javac --release 17 -d $env:TEMP_K2 tests/Stub.java
jar --create --file tests/fixture.jar --main-class Stub -C $env:TEMP_K2 Stub.class
node tests/smoke.cjs
```

Тест запускает временный Java-процесс на loopback, проверяет смену профиля, whitelist, запись параметров, старт, резервные копии, остановку и клиент привязки. Обычным тестам нужен доступ к локальным сокетам.

Для сетевого теста на Windows без доступной Java 17 задай `$env:CAMPFIRE_DOWNLOAD_TEST = "1"` перед запуском `node tests/smoke.cjs`. Тест скачает и запустит Temurin 17 на временном профиле, затем проверит повторный запуск. Для проверки распаковки Linux задай `CAMPFIRE_TEST_TAR` с путём к проверенному архиву Temurin JRE x64 и запусти `cargo test --locked --release real_linux_archive -- --ignored`.

Отдельный интеграционный тест `forge_copy` пропускается по умолчанию. Он рассчитан на одноразовую копию доверенной сборки с уже принятой EULA и собственным runtime. Не указывай в `KOSTER_FORGE_TEST_ROOT` папку рабочего сервера.

## Локальные данные

Не добавляй в Git каталоги `data`, `servers`, `runtime`, `runtimes` и `backups`. Перед отправкой диагностических данных убери ключи, адреса, имена устройств и персональные данные. Скриншот в README снят с демонстрационными данными.

## Выпуск подписанного обновления

Публичный ключ в `src/release.pub` содержит 32 байта Ed25519. Закрытая часть хранится только у издателя. Сценарий `tools/New-ReleaseKey.ps1` предназначен исключительно для первичной настройки нового проекта. Для следующего релиза **не меняй ключ**. Установленные приложения доверяют встроенному ключу. При его утрате переход на другой ключ потребует ручной установки доверенной версии.

1. Проверь изменения в исходниках и сценариях сборки, обнови версии Cargo, npm, lock-файлы, README и `docs/release-notes.txt`. Собирать и подписывать можно только из доверенной копии. Не запускай непроверенные изменения под учётной записью издателя.
2. Собери интерфейс, затем исполняемые файлы Windows x64 и Linux x64. Проверь тесты. Для macOS запусти workflow «macOS Apple Silicon» на том же коммите. Сверь SHA коммита, успешное прохождение тестов и SHA-256 бинарника из лога. Из артефакта campfire-macos-arm64 извлеки файл campfire. Подписывать релиз в CI не нужно. Для путей разработчика в диагностических строках используй `--remap-path-prefix` в RUSTFLAGS. Более специфичный префикс передавай последним.
3. На компьютере издателя нужны PowerShell 7, Git for Windows с GNU tar, Node.js, загруженные зависимости Rust и npm. Запусти из корня проекта со свежими бинарниками. Если пути для Windows и Linux опустить, сценарий запустит сборку из исходников. Для второй платформы в этом случае нужен настроенный Linux musl cross-toolchain.

```powershell
./tools/Release.ps1 -OutputDir ./release-out -Notes docs/release-notes.txt -WindowsBinary ./target/release/koster.exe -LinuxBinary ./target/x86_64-unknown-linux-musl/release/koster -MacBinary ./target/macos/campfire
$env:CAMPFIRE_RELEASE = (Resolve-Path ./release-out).Path
cargo test --locked --release signed_assets -- --ignored
```

Сценарий проверяет архивы, подписывает точные байты UTF-8 манифеста и создаёт SHA256.txt. Подпись хранится отдельно в 64-байтовом `update.json.sig`. В манифест входят репозиторий, версия, заметки и размер, SHA-256 архива и программы для каждой платформы. Не изменяй JSON после подписания. Ключ в `%LOCALAPPDATA%/CampfireSigning/release-v1.dpapi` защищён DPAPI текущей учётной записи Windows. Файл нельзя публиковать. Отдельная копия зашифрованного файла сама по себе не обеспечивает восстановление после потери профиля Windows.

4. Для проверки замены и отката укажи в `CAMPFIRE_OLD` полный путь к доверенному бинарнику с поддержкой обновлений и меньшей тестовой версией. Выполни `cargo test --locked --release process_handoff -- --ignored --nocapture`. Используются временные каталоги и loopback. Для проверки загрузки с GitHub после публикации используй тест `public_upgrade` с теми же переменными.
5. Создай черновик GitHub Release с тегом `v<версия>`. Загрузи четыре архива, SHA256.txt, update.json и update.json.sig. Сверь хеши и опубликуй. Для беты включи Pre-release. В GitHub и в приложение не передавай закрытый ключ или токены.

При обновлении Linux с переменной окружения `INVOCATION_ID` процесс проверки остаётся родительским процессом сервиса. В обычной графической сессии обновлённая программа работает самостоятельно. Для systemd проверь доступность записи в каталог приложения и перезапуск на своём unit-файле.

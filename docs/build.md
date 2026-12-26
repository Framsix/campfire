# Сборка Campfire

[Установка готовой версии](../README.md) · [Настройка сервера](setup.md)

Для разработки нужны Rust stable с поддержкой edition 2024, нативный C-компилятор, Node.js 24 и npm. На Windows подойдёт Visual Studio Build Tools с компонентами C++ и Windows SDK. Для Linux установи стандартные инструменты сборки, включая GCC. SQLite собирается из исходников.

## Собрать на своей ОС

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
| `target/release/koster` | Для Linux-сервера скопируй как `campfire` и запусти `./campfire` |

Каталог приложения определяется по расположению бинарника. Параметр `--headless` отключает автоматическое открытие браузера. Привязка клиента выполняется локально на сервере.

## Устройство проекта

- `src/control.rs` — запуск, локальный API панели и взаимодействие клиента с сервером.
- `src/net.rs` — HTTPS для управления, проверка ключа, игровые подключения по LAN и Tailscale.
- `src/game.rs` — запуск JVM, консоль, мониторинг и SQLite. История во время игры пишется каждые 10 секунд и сохраняется 7 дней.
- `src/profile.rs` — поиск серверных папок, Java и загрузчиков.
- `src/runtime.rs` — подбор Java, загрузка Eclipse Temurin, проверка SHA-256 и распаковка.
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

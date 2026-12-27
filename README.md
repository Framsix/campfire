# <img src="ui/fire.svg" width="32" alt=""> Campfire · Костёр

Панель для домашнего сервера **Minecraft Java Edition**. Запускай сборки, отправляй команды, следи за нагрузкой и восстанавливай мир из резервных копий прямо в браузере.

[Скачать 2.0.0-beta.9](https://github.com/Framsix/campfire/releases/tag/v2.0.0-beta.9) · [Настройка сети](docs/setup.md#network) · [Сборка из исходников](docs/build.md)

![Обзор сервера в Костре — демонстрационный профиль](docs/overview.png)

## Что скачать

| Где запускаешь | Архив |
| --- | --- |
| Сервер Minecraft на Windows x64 | [Campfire Server · ZIP](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.9/Campfire-Server-Windows-x64.zip) |
| Сервер Minecraft на Linux x64 | [Campfire Server · TAR.GZ](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.9/Campfire-Server-Linux-x64.tar.gz) |
| Сервер Minecraft на macOS · Apple Silicon | [Campfire Server · TAR.GZ](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.9/Campfire-Server-macOS-arm64.tar.gz) |
| Управление с другого ПК на Windows x64 | [Campfire PC · ZIP](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.9/Campfire-PC-Windows-x64.zip) |

**Для игры Костёр не нужен.** Клиент PC скачивает только администратор, если хочет управлять сервером с другого компьютера.

**Уже пользуешься beta.5 или beta.6?** Открой [«Обновления»](docs/setup.md#updates), выбери канал Beta и проверь обновления отдельно для сервера и ПК. Во время игры можно отложить установку до остановки Minecraft. С beta.1–beta.4 можно [перейти сразу вручную](docs/setup.md#updates).

## Первый запуск

1. Распакуй **Campfire Server** в отдельную папку с правом записи. Заранее ставить Java не нужно.
2. Положи готовую **серверную** сборку в `servers/survival/` рядом с программой. Например, путь к JAR получится `servers/survival/server.jar`. [Как найти Server Pack на CurseForge и куда распаковать →](docs/setup.md)
3. Запусти `Campfire.exe` на Windows или `./campfire` на Linux с рабочим столом и [macOS с Apple Silicon](docs/setup.md#mac). Панель откроется в браузере.
4. Выбери сборку. В «Настройках» проверь память и оставь Java в режиме «Авто». Если версия не определилась, [выбери её вручную](docs/setup.md#java). В разделе «Мир и сервер» ознакомься с [EULA](https://aka.ms/MinecraftEULA), прими её при согласии и нажми **«Сохранить»**.
5. Проверь «Сеть и доступ» и нажми **«Обзор → Запустить»**. Если нужна Java, Костёр предложит скачать её прямо на сервер. После загрузки подключись с этого же компьютера к `127.0.0.1:25565` или скопируй нужный сетевой адрес из «Обзора».

> При наличии Tailscale игра по умолчанию доступна устройствам, которым политика сети разрешает подключение к игровому порту. Для полностью локальной игры отключи эту опцию до запуска. Ключ управления оставь у себя.

[Как подключить друзей, управлять с другого ПК и сохранить мир →](docs/setup.md)

Поддерживаются готовые установки Vanilla, Forge, NeoForge, Fabric, Quilt и запуск выбранного серверного JAR. В релизе нет Java, игры, модов и миров. Для Linux x64 запуск панели, обновление и откат проверены в изолированном контейнере.

## Лицензия

[Campfire Noncommercial License 1.0](LICENSE) разрешает некоммерческое использование, изменения и бесплатное распространение на тех же условиях. Продажа оригинала и модификаций, платный доступ и коммерческий хостинг с Костром требуют отдельного письменного разрешения Framsix. У сторонних компонентов свои лицензии.

Независимый проект. Не связан с Mojang или Microsoft и не одобрен ими.

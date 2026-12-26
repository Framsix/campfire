# <img src="ui/fire.svg" width="32" alt=""> Campfire · Костёр

Панель для домашнего сервера **Minecraft Java Edition**. Запускай сборки, отправляй команды, следи за нагрузкой и восстанавливай мир из резервных копий прямо в браузере.

[Скачать 2.0.0-beta.2](https://github.com/Framsix/campfire/releases/tag/v2.0.0-beta.2) · [Настройка сети](docs/setup.md#network) · [Сборка из исходников](docs/build.md)

![Обзор сервера в Костре — демонстрационный профиль](docs/overview.png)

## Что скачать

| Где запускаешь | Файл для x64 |
| --- | --- |
| Сервер Minecraft на Windows | [Campfire Server · ZIP](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.2/Campfire-Server-Windows-x64.zip) |
| Сервер Minecraft на Linux | [Campfire Server · TAR.GZ](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.2/Campfire-Server-Linux-x64.tar.gz) |
| Управление с другого ПК на Windows | [Campfire PC · ZIP](https://github.com/Framsix/campfire/releases/download/v2.0.0-beta.2/Campfire-PC-Windows-x64.zip) |

**Для игры Костёр не нужен.** Клиент PC скачивает только администратор, если хочет управлять сервером с другого компьютера.

## Первый запуск

1. Распакуй **Campfire Server** в отдельную папку с правом записи. Установи [Java](https://adoptium.net/temurin/releases/) той версии, которая нужна твоей сборке.
2. Положи готовую **серверную** сборку в `servers/survival/` рядом с программой. Например, путь к JAR получится `servers/survival/server.jar`. Для нового сервера можно [скачать Vanilla](https://www.minecraft.net/download/server).
3. Запусти `Campfire.exe` на Windows или `./campfire` на Linux с рабочим столом. Панель откроется в браузере.
4. Выбери сборку. Проверь Java и лимит памяти в «Настройках». В разделе «Мир и сервер» ознакомься с [EULA](https://aka.ms/MinecraftEULA), прими её при согласии и нажми **«Сохранить»**.
5. Проверь «Сеть и доступ» и нажми **«Обзор → Запустить»**. После загрузки подключись с этого же компьютера к `127.0.0.1:25565` или скопируй нужный сетевой адрес из «Обзора».

> При наличии Tailscale игра по умолчанию доступна устройствам, которым политика сети разрешает подключение к игровому порту. Для полностью локальной игры отключи эту опцию до запуска. Ключ управления оставь у себя.

[Как подключить друзей, управлять с другого ПК и сохранить мир →](docs/setup.md)

Поддерживаются готовые установки Vanilla, Forge, NeoForge, Fabric, Quilt и запуск выбранного серверного JAR. В релизе нет Java, игры, модов и миров. Версия для Linux собрана, проверка запуска на Linux ещё предстоит.

Независимый проект. Не связан с Mojang или Microsoft и не одобрен ими.

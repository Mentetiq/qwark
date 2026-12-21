<div align="center">
  <img src="assets/banner.png" alt="Qwark — тихий сосед по рабочему столу" width="100%" />
</div>

<p align="center">
  <a href="README.md">English</a> · <strong>Русский</strong>
</p>

<p align="center">
  <img src="https://readme-typing-svg.demolab.com?font=Inter&weight=600&size=19&pause=1400&color=FFA476&center=true&vCenter=true&width=780&lines=%D0%A2%D0%B8%D1%85%D0%B8%D0%B9+%D1%81%D0%BE%D1%81%D0%B5%D0%B4+%D0%BD%D0%B0+%D0%B2%D0%B0%D1%88%D0%B5%D0%B9+%D0%BF%D0%B0%D0%BD%D0%B5%D0%BB%D0%B8+%D0%B7%D0%B0%D0%B4%D0%B0%D1%87.;%D0%A7%D0%B0%D1%82%2C+%D1%82%D0%B0%D0%B9%D0%BC%D0%B5%D1%80%D1%8B%2C+%D0%BF%D0%B0%D0%BC%D1%8F%D1%82%D1%8C%2C+%D0%BF%D0%BE%D0%B3%D0%BE%D0%B4%D0%B0+%E2%80%94+local-first+%D0%BD%D0%B0+Rust.;16+%D1%8F%D0%B7%D1%8B%D0%BA%D0%BE%D0%B2.+20+%D0%BB%D0%BE%D0%BA%D0%B0%D0%BB%D1%8C%D0%BD%D1%8B%D1%85+%D0%BD%D0%B5%D0%B9%D1%80%D0%BE%D0%B3%D0%BE%D0%BB%D0%BE%D1%81%D0%BE%D0%B2.+%D0%9E%D0%B4%D0%B8%D0%BD+%D0%BC%D0%B0%D0%BB%D0%B5%D0%BD%D1%8C%D0%BA%D0%B8%D0%B9+exe.;%D0%92+%D0%BF%D0%BE%D0%BA%D0%BE%D0%B5+%D0%B5%D0%B3%D0%BE+%D0%BD%D0%B5%D1%82.+%D0%9E%D0%B4%D0%B8%D0%BD+%D1%85%D0%BE%D1%82%D0%BA%D0%B5%D0%B9%3A+Ctrl%2BAlt%2BQ." alt="Typing SVG" />
</p>

<p align="center">
  <a href="https://github.com/Mentetiq/qwark/releases/latest"><img src="https://img.shields.io/badge/release-v0.2.0-252335?style=for-the-badge&logo=github&logoColor=FFA476" alt="Последний релиз" /></a>
  <img src="https://img.shields.io/badge/Windows-x64-252335?style=for-the-badge&logo=windows&logoColor=72D9FF" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Rust-1.92+-252335?style=for-the-badge&logo=rust&logoColor=FFA476" alt="Rust 1.92+" />
  <img src="https://img.shields.io/badge/Tauri_2-WebView2-252335?style=for-the-badge&logo=tauri&logoColor=FFD27D" alt="Tauri 2 · WebView2" />
  <img src="https://img.shields.io/badge/16_%D1%8F%D0%B7%D1%8B%D0%BA%D0%BE%D0%B2-20_%D0%B3%D0%BE%D0%BB%D0%BE%D1%81%D0%BE%D0%B2-252335?style=for-the-badge&logoColor=D7A1FF" alt="16 языков · 20 голосов" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-252335?style=for-the-badge&logo=opensourceinitiative&logoColor=72DFAA" alt="MIT License" /></a>
</p>

## { О проекте }

**Qwark** — тихий local-first компаньон для рабочего стола Windows от [Mentetiq](https://github.com/Mentetiq): один маленький `Qwark.exe`, который живёт как иконка-облачко с искрой в области уведомлений панели задач, а не как окно. Нажмите на иконку, **`Ctrl+Alt+Q`** в любом месте Windows или запустите exe ещё раз — и прямо **над иконкой** открывается стеклянный флайаут с хвостиком, указывающим на неё. Чат, таймеры, напоминания, память, погода, калькулятор, локальные нейроголоса, 16 языков интерфейса — всё в одном прозрачном окне WebView2 на Rust и **без единого слушающего порта**.

- **Живёт на панели задач, а не в окне** — в покое окно скрыто, приложение — это его иконка; на Windows 11 Qwark сам выводит её из «скрытых значков» на панель задач. Пока открыты флайаут или настройки, они видны на панели задач и в Alt+Tab; сработавшее напоминание открывает небольшой пузырь над иконкой.
- **Один маленький exe, без портов и браузера** — каждый API-вызов идёт внутри процесса через тот же axum-роутер, что и в тестах (`Router::oneshot` поверх Tauri IPC). Ничего не слушает сокет.
- **Local first** — детерминированные команды работают офлайн. Свободные ответы идут через один вставленный API-ключ (провайдер определяется по формату ключа) с запасным локальным Ollama-совместимым сервером.
- **20 локальных нейроголосов на 16 языках** — голоса Piper VITS синтезируются офлайн постоянным воркером; голос можно прослушать кликом. Громкость по умолчанию — **0** (тихо), пока вы её не поднимете.
- **16 полных языков интерфейса** — английский — мастер-таблица, русский написан вручную, ещё 14 локалей полные. При первом запуске Qwark сам выбирает язык оформления Windows: интерфейс, онбординг и голос по умолчанию.
- **Две темы RustonOS** — тёмная «сливовое стекло» и светлая «тёплый крем» (`Системная` / `Светлая` / `Тёмная`), размер текста, энергосбережение и таймер скрытия панели в **Настройки → Внешний вид**.
- **Ваши сообщения — под вашим контролем** — «Копировать» и «Изменить» у своих реплик (правка заменяет этот ход и все ответы после него), «Стоп» сохраняет частичный ответ, «Повторить вслух» озвучивает выбранным голосом.

## { Скриншоты }

<p align="center">
  <img src="assets/ru-onboarding.png" alt="Первый запуск Qwark — онбординг на русском, тёмная тема" width="100%" />
</p>

<p align="center">
  <img src="assets/ru-chat.png" alt="Чат-флайаут: таймер и память отвечают локально" width="31%" />
  <img src="assets/ru-chat-edit.png" alt="Редактирование своего сообщения во флайауте" width="31%" />
</p>

<p align="center">
  <sub>Стеклянный флайаут: таймеры и память отвечают локально, а <b>«Изменить»</b> у своей реплики заменяет этот ход и все ответы после него.</sub>
</p>

<p align="center">
  <img src="assets/ru-appearance.png" alt="Внешний вид — тёмная тема RustonOS" width="49%" />
  <img src="assets/shot-appearance-light.png" alt="Светлая тема RustonOS (English UI)" width="49%" />
</p>

<p align="center">
  <img src="assets/ru-voices.png" alt="20 локальных нейроголосов Piper на 16 языках" width="49%" />
  <img src="assets/ru-models.png" alt="Модели и ключи — один API-ключ или локальная модель" width="49%" />
</p>

<p align="center">
  <img src="assets/ru-automation.png" alt="Автоматизация и автозапуск для пользователя" width="72%" />
</p>

<p align="center">
  <sub>Настоящий <code>Qwark.exe</code>: онбординг на русском (язык подхватился сам) и флайаут 440×668 с хвостиком к иконке в трее.</sub>
</p>

<p align="center">
  <img src="assets/flyout-onboarding-ru.png" alt="Первый запуск Qwark — онбординг на русском" width="61%" />
  <img src="assets/flyout-panel.png" alt="Флайаут Qwark над иконкой в трее" width="27%" />
</p>

<p align="center">
  <img src="assets/flyout-tray.png" alt="Иконка Qwark в трее Windows 11" width="52%" />
  <img src="assets/flyout-notice.png" alt="Пузырь напоминания над иконкой в трее" width="38%" />
</p>

## { Возможности }

| Область | Что умеет |
| :--- | :--- |
| **Флайаут** | В покое окно скрыто. Клик по иконке в трее, `Ctrl+Alt+Q` или повторный запуск `Qwark.exe` — и прозрачный флайаут 440×668 открывается на 6 px выше панели задач, по центру иконки трея (`Shell_NotifyIconGetRect`), с ограничением по рабочей области и хвостиком к иконке. Открытие мышью — плавный рост из хвостика за 200 мс, горячая клавиша — мгновенно. Esc, шеврон, хоткей, иконка или таймер простоя прячут его обратно. |
| **Трей и Windows** | Нативная иконка в трее (ЛКМ — переключить, ПКМ — меню: открыть / настройки / автозапуск / выход), пробуждение второго экземпляра, рамка DWM отключена — видна только скруглённая стеклянная карточка, собственная строка заголовка у настроек и онбординга, пузырь уведомления не забирает фокус и не попадает в Alt+Tab. |
| **Чат** | Потоковые ответы через события `qwark:chat`: точки набора, мигающий курсор, кооперативный **Стоп** с сохранением частичного ответа, **Повторить вслух** нейроголосом, **Копировать** и **Изменить и отправить** у своих сообщений — правка обрезает этот ход и всё после него на сервере и отвечает заново. |
| **Локальные команды** | Время и дата, безопасный калькулятор (`+ − × ÷`, степени, `%`, корни, скобки), монетка / кубик / случайное число, таймеры, будильники (разово / ежедневно / по будням), напоминания (через интервал или на сегодня/завтра), список и отмена расписаний, память (запомнить / вспомнить / забыть), погода через Open-Meteo, открытие URL и `localhost` с портами и путями, веб-поиск, приложения из белого списка, буфер обмена, действия питания с подтверждением, блокировка экрана, чтение GitHub и создание issue с подтверждением. |
| **Модели и ключи** | Один вставленный API-ключ, провайдер определяется автоматически (`gsk_…`, `sk-or-…`, `sk-…`), ключ лежит в Windows Credential Manager и показывается только маской; проверка по кнопке; карточка локальной Ollama-совместимой модели с проверкой адреса и автоматическим локальным фолбэком. |
| **Голоса и речь** | 20 локальных нейроголосов Piper на 16 языках (английский, русский ×4, испанский, португальский, французский, немецкий, итальянский, китайский, японский, корейский, турецкий, польский, украинский, нидерландский, вьетнамский, индонезийский). Постоянный воркер, кэш клипов, прослушивание кликом в разделе **Голоса**, озвучка ответов при поднятой громкости, микрофон через WebView2 SpeechRecognition, если он доступен. |
| **Языки** | 16 полных локалей интерфейса (438 ключей интерфейса + 4 ключа действий с сообщениями = 442 на локаль, наборы ключей совпадают). На свежей базе язык оформления Windows подхватывается сам — интерфейс, предвыбор в онбординге и голос по умолчанию. |
| **Внешний вид** | Тема `Системная` / `Светлая` / `Тёмная`, язык интерфейса, размер текста (Мелкий / Обычный / Крупный), энергосбережение (без анимаций), скрытие панели в трей через 15 с / 30 с / 1 мин / 2 мин. Всё применяется сразу и хранится в SQLite. |
| **История и память** | Шторка истории с загрузкой / удалением / новым чатом, факты памяти подмешиваются в промпт модели, экспорт JSON без секретов, очистка истории. |
| **Автоматизация** | Автозапуск для пользователя через реальное значение `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (переключается и из меню в трее). |
| **Приватность** | SQLite в `%LOCALAPPDATA%\QwarkRS`, секреты в Windows Credential Manager, ноль слушающих портов, без телеметрии и аккаунтов. |

## { Как это устроено }

```
иконка в трее (кремовая плитка, облачко + искра — сама выводится на панель задач Windows 11)
   │  клик · Ctrl+Alt+Q · повторный запуск
   ▼
Qwark.exe — одно прозрачное окно WebView2 без рамки (Tauri 2, Rust)
   ├─ qwark_api · qwark_stream_chat ──► axum-роутер в процессе (без сокетов)
   │      ├─ локальные команды · калькулятор · таймеры · память
   │      ├─ потоковый LLM-клиент (облачный ключ или локальная Ollama) + фолбэк
   │      └─ погода · GitHub
   ├─ qwark_tts_speak ──► tts/piper_worker.py (постоянный) ──► байты WAV
   ├─ тики планировщика ──► qwark:notification ──► пузырь уведомления над треем
   ├─ WinAPI: RegisterHotKey · Shell_NotifyIconGetRect · NotifyIconSettings
   └─ SQLite (история, память, расписания) + Windows Credential Manager
```

- Rust 2024, `tauri 2` + WebView2, `axum`-роутер вызывается внутри процесса, `rusqlite` (встроенный SQLite), `reqwest` с rustls, `winreg` для вывода иконки в трей и автозапуска.
- Веб-интерфейс — обычные HTML/CSS/JS, вшитые в exe: без Node-сборки и фреймворков.
- `src/bin/qwark-web.rs` (`qwark-web`) — тестовый loopback-harness только для Playwright; поставляемый exe никогда не открывает порт.

## { Скачать }

Возьмите **`Qwark.exe`** из [последнего релиза](https://github.com/Mentetiq/qwark/releases/latest) и запустите — Windows 10/11 x64 с WebView2 Runtime (на актуальной Windows уже есть).

- Exe **не подписан**, поэтому SmartScreen при первом запуске может спросить подтверждение (`Подробнее → Выполнить в любом случае`).
- **Нейроголоса — опционально.** Без них exe работает; чтобы включить озвучку, положите рядом рантайм Piper и модели голосов (или клонируйте репозиторий):

```powershell
python -m venv .venv
.\.venv\Scripts\pip install piper-tts
# папки голосов кладутся в models\vits-piper-*  (каталог голосов ниже)
```

  Qwark ищет `tts/piper_worker.py`, `models/` и `.venv\Scripts\python.exe` рядом с exe (поднимаясь на пару уровней из `target\debug` / `target\release` при запуске из исходников) или в `QWARK_HOME`.

## { Сборка из исходников }

Нужно: Windows x64, Rust 1.92+ с тулчейном MSVC, WebView2 Runtime.

```powershell
git clone https://github.com/Mentetiq/qwark.git
cd qwark
cargo build --release --bin qwark
copy target\release\qwark.exe Qwark.exe
.\Qwark.exe
```

- Каталог данных: `%LOCALAPPDATA%\QwarkRS` (`qwark.db`, `qwark.log`); переопределяется `QWARK_RS_DATA_DIR`.
- `QWARK_SYSTEM_LANGUAGE` переопределяет определённый язык системы (тесты фиксируют им `en` / `ru`).
- `QWARK_TTS_PYTHON` и `QWARK_HOME` управляют поиском голосового рантайма; `QWARK_GROQ_BASE_URL`, `QWARK_OPENAI_BASE_URL`, `QWARK_OPENROUTER_BASE_URL`, `QWARK_OLLAMA_BASE_URL`, `QWARK_GITHUB_API_URL`, `QWARK_GEO_BASE_URL`, `QWARK_FORECAST_BASE_URL` подменяют апстримы для тестов и прокси.
- `QWARK_INSECURE_MEMORY_SECRETS=1` заменяет хранилище секретов на память — только для тестов и скриншотов, не для реальных ключей.

<details>
<summary><b>Каталог голосов — 20 голосов на 16 языках</b></summary>

| Язык | Голоса | Папки моделей в `models/` |
| :--- | :--- | :--- |
| Английский | Ryan, Amy | `vits-piper-en_US-ryan-medium`, `vits-piper-en_US-amy-medium` |
| Русский | Dmitri, Irina, Denis, Ruslan | `vits-piper-ru_RU-dmitri-medium`, `vits-piper-ru_RU-irina-medium`, `vits-piper-ru_RU-denis-medium`, `vits-piper-ru_RU-ruslan-medium` |
| Испанский | Dave | `vits-piper-es_ES-davefx-medium` |
| Португальский (Бразилия) | Faber | `vits-piper-pt_BR-faber-medium` |
| Французский | Tom | `vits-piper-fr_FR-tom-medium` |
| Немецкий | Thorsten | `vits-piper-de_DE-thorsten-medium` |
| Итальянский | Paola | `vits-piper-it_IT-paola-medium` |
| Китайский | Huayan | `vits-piper-zh_CN-huayan-medium` |
| Японский | Captain | `vits-piper-ja_JP-hi_fi_captain-medium` |
| Корейский | KSS | `vits-piper-ko_KR-kss-medium` |
| Турецкий | DFKI | `vits-piper-tr_TR-dfki-medium` |
| Польский | Gosia | `vits-piper-pl_PL-gosia-medium` |
| Украинский | Lada | `vits-piper-uk_UA-lada-medium` |
| Нидерландский | Ronnie | `vits-piper-nl_NL-ronnie-medium` |
| Вьетнамский | Vais | `vits-piper-vi_VN-vais1000-medium` |
| Индонезийский | News | `vits-piper-id_ID-news_tts-medium` |

В каждой папке — `<voice>.onnx` и `<voice>.onnx.json` (из коллекции `rhasspy/piper-voices`). `piper-tts` распространяется под GPL-3.0-or-later и ставится в ваш собственный `.venv`, а не вшивается в exe.

</details>

## { Тесты }

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test                                              # 81 unit + 22 API integration tests

cargo build --bin qwark-web
python replica/scripts/e2e.py --binary target/debug/qwark-web.exe   # Playwright: все экраны, 16 локалей, TTS

cargo build --bin qwark
python replica/scripts/native_smoke.py --exe target/debug/qwark.exe # настоящий exe с WebView2 через CDP
python replica/scripts/contrast.py                                  # отчёты контраста WCAG AA
```

| Слой | Что проверяет | Свежий отчёт |
| :--- | :--- | :--- |
| Unit + API (`cargo test`) | парсеры, калькулятор, настройки, хранилище секретов, каскады БД и обрезка ветки при правке, промпт, SSE, голоса, помощники WAV/TTS; настоящий axum-роутер с фейковыми LLM / системой / погодой / автозапуском и реальным синтезом Piper | — |
| Браузерный E2E (`e2e.py`) | онбординг и живое переключение всех 16 локалей, настройки, сохранение/проверка/удаление API-ключа, превью Piper через `/api/tts`, подсказка при Replay на громкости 0, копирование и правка своих сообщений, Stop, история, экспорт, поиск, автозапуск, страница дизайна, мобильная раскладка, автоязык на имитации русской системы | [`replica/e2e-report.txt`](replica/e2e-report.txt) |
| Нативный smoke (`native_smoke.py`) | поставляемый exe через WebView2 CDP: окно онбординга, вывод иконки в трей (`IsPromoted`), скрытое состояние покоя, геометрия флайаута по `Ctrl+Alt+Q` над панелью задач с видимым хвостиком и без рамки, присутствие в панели задач / Alt+Tab, WAV из `qwark_tts_speak`, автозапуск через реестр, потоковый чат, копирование реплики в буфер Windows и правка через `qwark_stream_chat`, Stop, Replay, пузырь уведомления, единственный экземпляр, ноль слушающих портов, чистый выход, русский автоязык | [`replica/native-smoke-report.txt`](replica/native-smoke-report.txt) |

## { Структура проекта }

```
qwark/
├─ src/                     десктопная оболочка (Tauri 2), API-роутер, ассистент, TTS, голоса, языки
│  ├─ main.rs               флайаут в трее: режимы окна, привязка к иконке, DWM, хоткей, single instance
│  ├─ api.rs / db.rs …      axum-роутер, схема SQLite, настройки, хранилище секретов, планировщик, ассистент
│  ├─ tts.rs / voices.rs    мост к воркеру Piper, WAV + кэш, каталог 20 голосов
│  └─ bin/qwark-web.rs      loopback-harness для тестов (не поставляется)
├─ web/                     вшитый интерфейс: index.html, assets/app.css, app.js, i18n.js (16 локалей), SVG-логотип
├─ icons/                   иконки приложения и трея (PNG 16–256 px + icon.ico), генерирует make_icons.py
├─ tts/piper_worker.py      постоянный воркер синтеза Piper (JSON-строки, base64 PCM)
├─ tests/api.rs             интеграционные API-тесты на реальном роутере + SQLite
├─ replica/                 дизайн-система, архитектура, матрица фич, журнал сборки, отчёты тестов, скрипты
├─ assets/                  баннер и скриншоты для этого README
├─ capabilities/            файл разрешений Tauri
├─ Cargo.toml · build.rs · tauri.conf.json
└─ LICENSE                  MIT
```

## { Документация }

- [`replica/architecture.md`](replica/architecture.md) — стек, схема БД, таблица API, режимы окна, краевые случаи, карта фронтенда.
- [`replica/design/components.md`](replica/design/components.md) — токены и компоненты RustonOS (флайаут, трей, заголовок окна, сообщения, логотип).
- [`replica/features.csv`](replica/features.csv) — матрица фич (53 фичи, все must-have закрыты).
- [`replica/build-log.md`](replica/build-log.md) — журнал сборки по экранам и результаты проверок.
- [`replica/scripts/make_icons.py`](replica/scripts/make_icons.py) — перегенерирует иконки логотипа из чистой векторной геометрии; `banner.html` рисует баннер выше.

## { Ограничения }

- Только Windows (Windows 10/11 x64); exe не подписан, установщика и автообновления нет.
- Для нейроголосов нужны рантайм Piper и модели голосов рядом с Qwark (см. «Скачать»); без них всё остальное работает, а Replay честно сообщает, что нейроголос недоступен.
- 14 из 16 локалей интерфейса машинно-переведены с английского мастера; меню в трее остаётся на русском.
- Нет wake word, акустического barge-in и локального распознавания речи Whisper/GigaAM: кнопка микрофона использует WebView2 SpeechRecognition, если он доступен.
- Разбор напоминаний понимает относительные интервалы и время на сегодня/завтра, но не свободные даты вроде «19 апреля».
- Стекло сделано на CSS поверх прозрачного окна — без системного Acrylic/Mica-размытия.

## { Благодарности }

- **Дизайн и код** — [Ярослав (synt2x)](https://github.com/synt2x) в [Mentetiq](https://github.com/Mentetiq).
- **Визуальный язык** — RustonOS: сливовое стекло, тёплый персиковый акцент, шрифты Inter/Segoe, окна 21 px; логотип и баннер добавляют закатный градиент в духе GTA6 (маджента → коралл → персик → золото) на кремовой плитке.
- **Голоса** — Piper от Rhasspy (`rhasspy/piper-voices`, `piper-tts`).
- **Лицензия** — [MIT](LICENSE).

---

<p align="center">
  <img src="assets/icon.png" alt="Qwark" width="46" />
</p>

<p align="center">
  <sub>{ MENTETIQ · QWARK · ТИХИЙ СОСЕД НА ВАШЕЙ ПАНЕЛИ ЗАДАЧ }</sub>
</p>

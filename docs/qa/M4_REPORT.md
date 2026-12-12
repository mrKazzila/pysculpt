# M4 — Developer Experience & Release Readiness

## Статус

**REVIEW — реализация завершена, готова к независимой финальной приёмке MVP.**
Локальные проверки PASS. Это не разрешение на публикацию и не утверждение о
прохождении удалённого CI. M3 принят владельцем 10 декабря 2026 года согласно
M3_ACCEPTANCE_REPORT.md. Дополнительного разрешения на реализацию не требовалось.

## Реализовано

- `check --output-format text|json`, text по умолчанию; единый JSON v1 на stdout,
  включая ошибки конфигурации после разбора аргументов.
- `rules`: оба правила с именами и описаниями в стабильном порядке.
- `explain PSC001|PSC002`: встроенные объяснения, примеры, настройки, ограничения,
  явное отсутствие autofix; неизвестное правило возвращает 2.
- `init`: полный самостоятельный TOML со всеми 25 категориями, равноприоритетными
  группами, select/ignore/exclude и комментариями. `init --stdout` не пишет файлы.
  create_new(true) защищает существующие файлы, каталоги и ссылки, включая битые.
- CI Linux/macOS/Windows, отдельный MSRV job, ручная подготовка пяти нативных
  релизных targets без публикации; архивы и SHA-256.
- Публичные README, конфигурационная и JSON документация, объяснения правил,
  инструкции установки, contributing, changelog и release preparation.

## JSON-контракт

[Описание](../JSON_OUTPUT.md), [машиночитаемая схема](../json-schema-v1.json).
Верхний уровень: schema_version=1, summary, violations, errors.
Summary различает discovered_files, checked_files, failed_files,
violation_count и error_count. Ошибки discovery не увеличивают failed_files;
файлы с lint-нарушениями включены в checked_files.

Нарушение содержит rule_id, rule_name, path, scope, message, element и preceding.
Каждая декларация содержит исходное nullable name, стабильный category, range,
line и column. Диапазон — полуоткрытые UTF-8 byte offsets исходного файла с BOM;
строки и Unicode scalar columns начинаются с 1, BOM не считается колонкой.
LF/CRLF/CR не нормализуют диапазоны. Module scope представлен null.

Ошибка содержит kind/path/message и nullable range/line/column. Виды ошибок:
discovery, read, encoding, parse, file, configuration, execution.
Пустые массивы — [], отсутствующие значения — null. Цветов, timestamps и durations
нет. Порядок массивов сохраняет порядок Run. Повторные запуски идентичны.

Добавление полей допустимо в v1; удаление/переименование, смена типов, единиц
диапазонов и смысла счётчиков требует новой версии. Текст сообщений и порядок
ключей не являются машинными идентификаторами. Clap-ошибки до dispatch сохраняют
stderr/text и exit 2; JSON для них, help/version, crashes или broken stdout не
обещан. Exit 2 имеет приоритет над lint exit 1; clean/empty дают 0.

## Команды и фактический вывод

Все команды запускались через пересобранный `./target/release/pysculpt` в
изолированном временном каталоге. Полный stdout/stderr и exit всех 15 команд:
M4_SMOKE_OUTPUT.txt ([archive recovery](README.md#local-archive)).

```text
$ pysculpt --version
pysculpt 0.1.0
# exit 0

$ pysculpt check clean.py
Checked 1 Python file.
All checks passed!
# exit 0

$ pysculpt rules
PSC001 — class-member-order: Check declaration order within each class, including nested classes and Enums.
PSC002 — module-member-order: Check declaration order among direct module statements.
# exit 0

$ pysculpt init
Created pysculpt.toml
# exit 0; повторный init: exit 2, существующий файл сохранён
```

Фактический clean JSON:

```json
{"schema_version":1,"summary":{"discovered_files":1,"checked_files":1,"failed_files":0,"violation_count":0,"error_count":0},"violations":[],"errors":[]}
```

| Smoke | Exit | Результат |
|---|---:|---|
| --help | 0 | PASS |
| --version | 0 | PASS |
| check clean.py | 0 | PASS |
| check bad.py | 1 | PASS, оба правила |
| check clean.py --output-format json | 0 | PASS |
| check bad.py --output-format json | 1 | PASS |
| check syntax.py --output-format json | 2 | PASS |
| rules | 0 | PASS |
| explain PSC001 | 0 | PASS |
| explain PSC002 | 0 | PASS |
| explain PSC003 | 2 | PASS, список допустимых правил |
| init | 0 | PASS |
| повторный init | 2 | PASS, защита файла |
| init --stdout | 0 | PASS, только TOML |
| check bad.py --config pysculpt.toml | 1 | PASS, эквивалентные defaults |

## Архитектурные решения

JSON — адаптер CLI Run/Diagnostic, без сериализации AST. Добавлено исходное
optional name в CLI Declaration рядом с прежним display name: это сохраняет null
для безымянных конструкций и оставляет прежний текстовый вывод.
Метаданные двух правил в cli.rs используются clap, конфигурацией, runner,
JSON, rules и explain. Динамического реестра нет.

Init группирует ALL категории по priority существующего CanonicalOrder::default
через BTreeMap. Каноническая таблица не дублируется и не меняется.
Core, parser, classification, recognition, bindings, model, order, discovery,
text reporter и LICENSE побайтно совпадают с состоянием до M4. Изменений публичного
библиотечного API нет. Новая зависимость — serde_json 1.0.157; прежние Ruff pins
0.0.23 сохранены. Сборка MSRV подтверждена фактическим запуском.

## Изменённые файлы

Список относительно рабочего дерева до M4, а не Initial commit. До начала работы
README уже был изменён, а Cargo/src/tests/docs были untracked. Пользовательские
материалы сохранены. Git history содержит только `08ace30 Initial commit`, поэтому
сравнение с отдельным принятым коммитом M3 невозможно.

### Изменены

- `src/config.rs`
- `src/runner.rs`
- `src/main.rs`
- `src/cli.rs`
- `tests/cli.rs`
- `docs/ARCHITECTURE.md`
- `docs/ROADMAP.md`
- `docs/RULES.md`
- `README.md`
- `Cargo.toml`
- `Cargo.lock`
- `.gitignore`

### Добавлены

- `src/json_reporter.rs`
- `src/init.rs`
- `tests/m4.rs`
- `demo/m4_regression.py`
- `demo/m4_realworld.py`
- `docs/RELEASING.md`
- `docs/JSON_OUTPUT.md`
- `docs/CONFIGURATION.md`
- `docs/json-schema-v1.json`
- `docs/INSTALLATION.md`
- `docs/explanations/PSC001.md`
- `docs/explanations/PSC002.md`
- `docs/qa/M4_SMOKE_OUTPUT.txt`
- `.github/workflows/ci.yml`
- `.github/workflows/release-artifacts.yml`
- `scripts/package_release.py`
- `CHANGELOG.md`
- `CONTRIBUTING.md`
- `docs/qa/M4_REPORT.md`

## Проверки

| Набор | Фактический результат |
|---|---|
| Rust stable 1.100.1 | **72/72**: все прежние 67 + 5 M4 |
| Rust MSRV 1.98.0 | **72/72** |
| M2 adversarial, demo/m2_edges.py | **13/13**, без пропусков |
| M2 black-box, demo/pysculpt_m2_acceptance.py | **21/21**, без пропусков |
| M3 configuration, demo/m3_config.py | **11/11** |
| M3 independent | **200** порядков, **400** комбинаций, **22** invalid, **17** discovery |
| M3 completion | **113/113**, включая **50** nested orders |
| M4 release Python regression | **15/15**, без пропусков на macOS |
| Smoke | **15/15**, ожидаемые exit и неизменные source bytes |
| Извлечённый macOS ARM64 архив | **15/15** M4 release tests |
| actionlint, оба workflow | **PASS**, exit 0 |

Rust: 20 CLI + 27 engine + 2 category identity + 18 style-guide + 5 M4.
Новые тесты используют независимые Python json/tomllib parsers, проверяют точные
поля/типы/диапазоны/счётчики, эквивалентность text/JSON, Unicode и line endings,
правила/конфигурацию, ошибки, init round-trip и filesystem protections.
Explain-примеры извлекаются и проходят реальный engine и release CLI.

В двух прежних Rust ожиданиях путей заменены фиксированные '/' на платформенные
Path-компоненты; полное сравнение состава и строк диагностик сохранено. Ни один
старый тест не удалён, прежние независимые скрипты не изменены. Адаптации help
ожиданий не понадобились. При первом запуске нового Python-теста исправлена
ошибка оракула: /var и /private/var на macOS сравниваются через samefile, а не
строково. Подтверждённых production-дефектов core не обнаружено.

Логи локальных команд находятся в каталоге исторической проверки; результаты выше
получены новым запуском, а не перенесены из прежних отчётов. Не выполнялись
расширенные несвязанные performance/stress campaigns и cargo package/publish.

### Реальный проект

FastStream: `<historical FastStream checkout>`, полный корень репозитория,
revision **7489680b7c048fb80cd393bc3cdee6add677f0f9**.
Проверено **2049** файлов, **451** нарушение: PSC001 **353**, PSC002 **98**,
ошибок **0**. SHA-256 полного текстового stdout:
`f8e560ad205d9d1a373d00c2bcf73562357c1e42f16e277c9b21e06bf7edf2dc` — совпадает с M3.

Новый demo/m4_realworld.py проверил полные diagnostic identities между text
и JSON, побайтовое равенство вывода implicit/generated defaults в обоих форматах,
select/ignore подмножества. Snapshot состава, прав, файловых хешей и целей ссылок
внешнего дерева (кроме .git) совпал до/после. Конфигурации создавались вне проекта.

## Quality gates

Все команды завершились с **exit 0**:

| Команда | Результат |
|---|---|
| cargo fmt --all -- --check | PASS |
| cargo clippy --locked --all-targets --all-features -- -D warnings | PASS |
| cargo test --locked --all-features | PASS, 72 |
| cargo build --locked --release | PASS |
| cargo +1.98.0 test --locked --all-features | PASS, 72 |
| cargo +1.98.0 build --locked --release | PASS |

Host: aarch64-apple-darwin. rustc stable 1.100.1 (20ddd0171), MSRV 1.98.0
(88d9e12ae); toolchains проверены через rustc --version --verbose.
`cargo metadata --locked --offline --format-version 1 --no-deps` — PASS.
Дополнительный native target release build — PASS. Rust предупреждения не
подавлялись; проверки не отключались.

## Кроссплатформенный статус

| Платформа | Runtime | Объём |
|---|---|---|
| macOS ARM64 | **PASS** | Локальные gates, исторические регрессии, M4, smoke, FastStream, архив |
| macOS Intel | **NOT TESTED** | Нативный artifact job подготовлен |
| Linux x86-64/ARM64 | **NOT TESTED** | CI/artifact jobs подготовлены, не исполнены |
| Windows x86-64 | **NOT TESTED** | CI/artifact jobs подготовлены, не исполнены |

Удалённые workflows не запускались: изменения не коммитились и не отправлялись.
Синтаксическая проверка actionlint не считается runtime verification.
Исторические PTY/POSIX Python suites выполняются в CI на Unix. На Windows
предусмотрены Rust tests и переносимый M4 release suite с проверкой путей,
игнорирования, Unicode/CRLF, JSON и hard links. Symlink privilege и POSIX modes
имеют явные условные skips; они не подменяют проверку Windows ACL/консоли.

## Готовность релиза

Package metadata complete: pysculpt **0.1.0**, MIT, README, repository
https://github.com/mrKazzila/pysculpt, Rust 1.98, keywords и categories.
Лицензия и сведения автора не менялись.

Подготовлены нативные targets:
`aarch64-apple-darwin`, `x86_64-apple-darwin`,
`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-pc-windows-msvc`. Все пять имеют jobs; их подготовка не означает
сертификацию совместимости. Архивы Unix — tar.gz, Windows — zip, рядом SHA-256.
Состав: executable, LICENSE, INSTALLATION.md. Workflow ручной, contents: read,
без создания тегов, релизов и публикации пакетов.

Локально подготовлен `dist/pysculpt-0.1.0-aarch64-apple-darwin.tar.gz`
(**1 916 406 байт**), SHA-256:
`ea8c7925e1ba4f31eb5841849e4ba337d704cddb2a0758b7b1c26076c0b3d1bd`.
Архив и checksum проверены, извлечённый executable запущен. Windows zip-ветка
подготовлена, но не исполнялась нативно. Документация готова; changelog отмечает
0.1.0 как Unreleased. cargo package не запускался, registry publication не было.

## Ограничения

Подтверждённых локальных production-блокеров нет. Перед публичным релизом нужны
независимая финальная приёмка и фактические нативные CI результаты заявляемых
платформ. Старые macOS, GNU libc distributions, musl и Windows ARM64 не
сертифицированы. Подпись/notarization и package-manager distribution отложены.

Сохранены ограничения распознавания M1–M3 и UTF-8 input boundary. Non-Unicode OS
paths отображаются lossy, что явно документировано. При write/sync failure init
может оставить неполный новый файл, но не перезаписывает существующие объекты.
Автоформатирование, autofix, LSP, кэширование и прочие out-of-scope возможности
не добавлены.

## Открытые решения владельца

1. Независимая финальная приёмка MVP и одобрение M4.
2. Отдельное разрешение на commit/push для выполнения удалённого CI.
3. После результатов CI — утверждение публичного релиза и целевых платформ.

## Рекомендация

Передать M4 на независимую финальную приёмку MVP. Затем, только по разрешению
владельца, выполнить remote CI и принять отдельное решение о публикации.
Коммитов, push, тегов, релизов и публикаций пакетов в M4 не выполнялось.
Distribution milestone не начинался.

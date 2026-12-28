use crate::{
    cli::{Rule, RuleFlags},
    discovery::Exclusions,
};
use pysculpt::{CanonicalOrder, ClassCategory, ModuleCategory, Order, OrderError};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    fmt, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use toml::{Table, Value};

const MAX_CONFIG_BYTES: usize = 1024 * 1024;
const CONFIG_SIZE_ERROR: &str = "Configuration exceeds the 1 MiB size limit";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    module: RawOrder,
    class: RawOrder,
    lint: RawLint,
    exclude: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawOrder {
    order: Option<Vec<Vec<String>>>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawLint {
    select: Option<Vec<String>>,
    ignore: Vec<String>,
    per_file_ignores: BTreeMap<String, Vec<String>>,
}

// Separate positive-only matchers let every matching pattern contribute rules.
type PerFileIgnores = [Exclusions; Rule::ALL.len()];

struct ValidatedConfig {
    order: CanonicalOrder,
    selected: HashSet<Rule>,
    ignored: HashSet<Rule>,
    exclusions: Exclusions,
    per_file_ignores: Option<PerFileIgnores>,
}

pub struct EffectiveConfig {
    pub order: CanonicalOrder,
    pub rules: HashSet<Rule>,
    pub exclusions: Exclusions,
    per_file_ignores: Option<PerFileIgnores>,
}

impl EffectiveConfig {
    pub(crate) fn file_ignores(&self, cwd: &Path, path: &Path) -> RuleFlags {
        let Some(matchers) = &self.per_file_ignores else {
            return RuleFlags::default();
        };
        let path = cwd.join(path);
        Rule::ALL
            .map(|rule| self.rules.contains(&rule) && matchers[rule.index()].matches(&path, false))
    }
}

pub struct ConfigError {
    pub path: PathBuf,
    kind: &'static str,
    message: String,
}

impl ConfigError {
    fn new(path: &Path, kind: &'static str, message: impl ToString) -> Self {
        Self {
            path: path.into(),
            kind,
            message: message.to_string(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Configuration {} error in {}: {}",
            self.kind,
            self.path.display(),
            self.message
        )
    }
}

fn order<C: Copy>(
    raw: Option<Vec<Vec<String>>>,
    setting: &str,
    all: &[C],
    key: fn(C) -> &'static str,
    other_scope: impl Fn(&str) -> bool,
    compile: impl FnOnce(&[&[C]]) -> Result<Order<C>, OrderError<C>>,
) -> Result<Order<C>, String>
where
    Order<C>: Default,
{
    let Some(raw) = raw else {
        return Ok(Order::default());
    };
    if raw.is_empty() {
        return Err(format!("{setting} must contain at least one group"));
    }
    let mut groups = Vec::with_capacity(raw.len());
    for (index, group) in raw.into_iter().enumerate() {
        let categories = group
            .into_iter()
            .map(|name| {
                all.iter()
                    .copied()
                    .find(|&category| key(category) == name)
                    .ok_or_else(|| {
                        let reason = if other_scope(&name) {
                            "category belongs to the other scope"
                        } else {
                            "unknown category"
                        };
                        format!("{setting}[{index}]: {reason} {name:?}")
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        groups.push(categories);
    }
    let groups: Vec<_> = groups.iter().map(Vec::as_slice).collect();
    compile(&groups).map_err(|error| {
        let reason = match error {
            OrderError::EmptyGroup => "groups must not be empty".into(),
            OrderError::Duplicate(category) => format!("duplicate category {:?}", key(category)),
            OrderError::Missing(category) => format!("missing category {:?}", key(category)),
        };
        format!("{setting}: {reason}")
    })
}

fn rules(values: Vec<String>, setting: &str, path: &Path) -> Result<HashSet<Rule>, ConfigError> {
    values
        .into_iter()
        .map(|value| {
            Rule::parse(&value).ok_or_else(|| {
                let expected = Rule::ALL.map(|rule| rule.metadata().id).join(" or ");
                ConfigError::new(
                    path,
                    "rule",
                    format!("{setting}: unknown rule {value:?}; expected {expected}"),
                )
            })
        })
        .collect()
}

fn per_file_ignores(
    raw: BTreeMap<String, Vec<String>>,
    path: &Path,
    base: &Path,
) -> Result<Option<PerFileIgnores>, ConfigError> {
    const SETTING: &str = "lint.per-file-ignores";
    if raw.is_empty() {
        return Ok(None);
    }
    let entries = raw
        .into_iter()
        .map(|(pattern, values)| {
            let ignored = rules(values, &format!("{SETTING}[{pattern:?}]"), path)?;
            Ok((pattern, ignored))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let compile = |rule: Option<Rule>| {
        let patterns = entries.iter().filter_map(|(pattern, ignored)| {
            rule.map_or_else(|| ignored.is_empty(), |rule| ignored.contains(&rule))
                .then_some(pattern.as_str())
        });
        Exclusions::new(base, SETTING, patterns)
            .map_err(|error| ConfigError::new(path, "exclusion", error))
    };
    // Empty rule lists are valid, but their patterns still need validation.
    compile(None)?;
    let mut matchers = PerFileIgnores::default();
    for rule in Rule::ALL {
        matchers[rule.index()] = compile(Some(rule))?;
    }
    Ok(Some(matchers))
}

impl RawConfig {
    fn validate(self, path: &Path) -> Result<ValidatedConfig, ConfigError> {
        let category_error = |error| ConfigError::new(path, "order", error);
        let module = order(
            self.module.order,
            "module.order",
            ModuleCategory::ALL,
            ModuleCategory::key,
            |name| {
                ClassCategory::ALL
                    .iter()
                    .any(|category| category.key() == name)
            },
            Order::<ModuleCategory>::from_groups,
        )
        .map_err(category_error)?;
        let class = order(
            self.class.order,
            "class.order",
            ClassCategory::ALL,
            ClassCategory::key,
            |name| {
                ModuleCategory::ALL
                    .iter()
                    .any(|category| category.key() == name)
            },
            Order::<ClassCategory>::from_groups,
        )
        .map_err(category_error)?;
        let selected = match self.lint.select {
            Some(values) => rules(values, "lint.select", path)?,
            None => HashSet::from(Rule::ALL),
        };
        let ignored = rules(self.lint.ignore, "lint.ignore", path)?;
        let base = path
            .parent()
            .expect("configuration path is absolute and has a file name")
            .canonicalize()
            .map_err(|error| ConfigError::new(path, "reading", error))?;
        let exclusions = Exclusions::new(&base, "exclude", self.exclude.iter().map(String::as_str))
            .map_err(|error| ConfigError::new(path, "exclusion", error))?;
        let per_file_ignores = per_file_ignores(self.lint.per_file_ignores, path, &base)?;

        Ok(ValidatedConfig {
            order: CanonicalOrder { module, class },
            selected,
            ignored,
            exclusions,
            per_file_ignores,
        })
    }
}

impl Default for ValidatedConfig {
    fn default() -> Self {
        Self {
            order: CanonicalOrder::default(),
            selected: HashSet::from(Rule::ALL),
            ignored: HashSet::new(),
            exclusions: Exclusions::default(),
            per_file_ignores: None,
        }
    }
}

fn load(path: &Path) -> Result<Option<ValidatedConfig>, ConfigError> {
    let read_error = |error| ConfigError::new(path, "reading", error);
    if !fs::metadata(path).map_err(read_error)?.is_file() {
        return Err(read_error(io::Error::other("expected a regular file")));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    let file = options.open(path).map_err(read_error)?;
    if !file.metadata().map_err(read_error)?.is_file() {
        return Err(read_error(io::Error::other("expected a regular file")));
    }
    let source = read_source(file).map_err(read_error)?;
    parse(&source, path)
}

pub(crate) fn read_source(reader: impl Read) -> io::Result<String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_CONFIG_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_CONFIG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            CONFIG_SIZE_ERROR,
        ));
    }
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn parse(source: &str, path: &Path) -> Result<Option<ValidatedConfig>, ConfigError> {
    if source.len() > MAX_CONFIG_BYTES {
        return Err(ConfigError::new(path, "reading", CONFIG_SIZE_ERROR));
    }
    let table = source
        .parse::<Table>()
        .map_err(|error| ConfigError::new(path, "TOML parsing", error))?;
    let value = if path
        .file_name()
        .is_some_and(|name| name == "pyproject.toml")
    {
        let Some(value) = table.get("tool").and_then(|tool| tool.get("pysculpt")) else {
            return Ok(None);
        };
        value.clone()
    } else {
        Value::Table(table)
    };
    let schema_error = |message| ConfigError::new(path, "schema", message);
    let Some(settings) = value.as_table() else {
        return Err(schema_error(
            "invalid type for tool.pysculpt, expected a table".into(),
        ));
    };
    // Serde also accepts positional arrays for structs. These settings are tables.
    for key in ["module", "class", "lint"] {
        if settings.get(key).is_some_and(|value| !value.is_table()) {
            return Err(schema_error(format!(
                "invalid type for {key}, expected a table"
            )));
        }
    }
    let raw: RawConfig = value
        .try_into()
        .map_err(|error: toml::de::Error| schema_error(error.to_string()))?;
    raw.validate(path).map(Some)
}

/// Validate generated pyproject content through the same parser and schema as check.
pub fn validate_pyproject(source: &str, path: &Path) -> Result<(), ConfigError> {
    parse(source, path)?
        .ok_or_else(|| ConfigError::new(path, "schema", "missing the [tool.pysculpt] namespace"))?;
    Ok(())
}

fn present(path: &Path) -> Result<bool, ConfigError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ConfigError::new(path, "discovery", error)),
    }
}

fn discover(cwd: &Path) -> Result<ValidatedConfig, ConfigError> {
    for directory in cwd.ancestors() {
        let standalone = directory.join("pysculpt.toml");
        if present(&standalone)?
            && let Some(config) = load(&standalone)?
        {
            return Ok(config);
        }
        let pyproject = directory.join("pyproject.toml");
        if present(&pyproject)?
            && let Some(config) = load(&pyproject)?
        {
            return Ok(config);
        }
    }
    Ok(ValidatedConfig::default())
}

pub fn resolve(
    cwd: &Path,
    explicit: Option<&Path>,
    select: Option<Vec<Rule>>,
    ignore: Option<Vec<Rule>>,
) -> Result<EffectiveConfig, ConfigError> {
    let config = if let Some(path) = explicit {
        let path = cwd.join(path);
        if path.extension().is_none_or(|ext| ext != "toml") {
            return Err(ConfigError::new(&path, "format", "expected a .toml file"));
        }
        load(&path)?.ok_or_else(|| {
            ConfigError::new(&path, "schema", "missing the [tool.pysculpt] namespace")
        })?
    } else {
        discover(cwd)?
    };
    let mut rules = select.map_or(config.selected, |rules| rules.into_iter().collect());
    let ignored = ignore.map_or(config.ignored, |rules| rules.into_iter().collect());
    rules.retain(|rule| !ignored.contains(rule));
    Ok(EffectiveConfig {
        order: config.order,
        rules,
        exclusions: config.exclusions,
        per_file_ignores: config.per_file_ignores,
    })
}

#[cfg(test)]
mod hardening_tests {
    use super::*;

    #[test]
    fn configuration_size_limit_is_inclusive_for_reads_and_parsing() {
        let base = tempfile::tempdir().unwrap();
        let path = base.path().join("pysculpt.toml");
        for size in [1_048_575usize, 1_048_576, 1_048_577] {
            let source = format!("#{}", " ".repeat(size - 1));
            assert_eq!(read_source(source.as_bytes()).is_ok(), size <= 1_048_576);
            let result = parse(&source, &path);
            assert_eq!(
                result.is_ok(),
                size <= 1_048_576,
                "{}",
                result
                    .as_ref()
                    .err()
                    .map(ToString::to_string)
                    .unwrap_or_default()
            );
        }
    }
}

use clap::{Parser, Subcommand, ValueEnum, ValueHint};
use clap_complete::aot::Shell;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about, disable_help_subcommand = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Generate a shell completion script on stdout.
    Completions {
        /// Shell to generate completions for.
        shell: Shell,
    },
    /// Install shell completions for this user.
    InstallCompletions {
        /// Shell to configure (default: detect from SHELL).
        #[arg(long, value_enum)]
        shell: Option<InstallShell>,
        /// Confirm changes without prompting.
        #[arg(long)]
        yes: bool,
    },
    /// Check Python declaration order in files and directories.
    Check {
        /// Files or directories to check (default: current directory).
        #[arg(value_name = "PATH", default_value = ".", value_hint = ValueHint::AnyPath)]
        paths: Vec<PathBuf>,

        /// Control terminal colors.
        #[arg(long, value_enum, default_value_t = Color::Auto)]
        color: Color,

        /// Select text diagnostics or the versioned JSON report.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        output_format: OutputFormat,

        #[arg(
            short,
            long,
            help = "Print compact diagnostics grouped by file and scope."
        )]
        quiet: bool,

        /// Use this TOML configuration instead of searching from the working directory.
        #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath)]
        config: Option<PathBuf>,

        /// Disable persistent cache reads and writes.
        #[arg(long)]
        no_cache: bool,

        /// Use this directory for persistent check results.
        #[arg(long, value_hint = ValueHint::DirPath)]
        cache_dir: Option<PathBuf>,

        /// Replace selected rules with these IDs (comma-separated, repeatable).
        #[arg(long, value_delimiter = ',', value_enum)]
        select: Option<Vec<Rule>>,

        /// Replace ignored rules with these IDs (comma-separated, repeatable).
        #[arg(long, value_delimiter = ',', value_enum)]
        ignore: Option<Vec<Rule>>,
    },
    /// Clear persistent pysculpt check results.
    Clean {
        /// Clear the cache in this directory instead of the platform default.
        #[arg(long, value_hint = ValueHint::DirPath)]
        cache_dir: Option<PathBuf>,
    },
    /// List supported lint rules without loading project configuration.
    Rules,
    /// Explain a lint rule, including examples and limitations.
    Explain {
        #[arg(value_enum)]
        rule: Rule,
    },
    /// Initialize built-in defaults in a new pysculpt.toml or an existing pyproject.toml.
    Init {
        /// Append to the existing pyproject.toml in this directory (never merge).
        #[arg(long)]
        pyproject: bool,
        /// Print TOML without creating or changing any file.
        #[arg(long)]
        stdout: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum InstallShell {
    Bash,
    Zsh,
    Fish,
}

impl From<InstallShell> for Shell {
    fn from(shell: InstallShell) -> Self {
        match shell {
            InstallShell::Bash => Self::Bash,
            InstallShell::Zsh => Self::Zsh,
            InstallShell::Fish => Self::Fish,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OutputFormat {
    Text,
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Color {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rule {
    Psc001,
    Psc002,
}

pub struct RuleMetadata {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub explanation: &'static str,
}

const RULES: [RuleMetadata; 2] = [
    RuleMetadata {
        id: "PSC001",
        name: "class-member-order",
        description: "Check declaration order within each class, including nested classes and Enums.",
        explanation: include_str!("../docs/explanations/PSC001.md"),
    },
    RuleMetadata {
        id: "PSC002",
        name: "module-member-order",
        description: "Check declaration order among direct module statements.",
        explanation: include_str!("../docs/explanations/PSC002.md"),
    },
];

pub(crate) type RuleFlags = [bool; Rule::ALL.len()];

impl Rule {
    pub const ALL: [Self; 2] = [Self::Psc001, Self::Psc002];

    pub fn metadata(self) -> &'static RuleMetadata {
        &RULES[self.index()]
    }

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Psc001 => 0,
            Self::Psc002 => 1,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|rule| rule.metadata().id == value)
    }
}

impl ValueEnum for Rule {
    fn value_variants<'a>() -> &'a [Self] {
        &Self::ALL
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        Some(clap::builder::PossibleValue::new(self.metadata().id))
    }
}

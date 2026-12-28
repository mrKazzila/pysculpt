mod cache;
mod cli;
mod config;
mod discovery;
mod init;
mod install_completions;
mod json_reporter;
mod reporter;
mod runner;
mod suppression;
mod worker;

use clap::{CommandFactory, Parser};
use cli::{Cli, Command, OutputFormat, Rule};
use reporter::TextOutput;
use std::{
    io::{self, Write},
    process::ExitCode,
};

fn run() -> io::Result<ExitCode> {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().as_deref() == Some(std::ffi::OsStr::new(worker::ARGUMENT))
        && arguments.next().is_none()
    {
        worker::run()?;
        return Ok(ExitCode::SUCCESS);
    }
    let (paths, color, output_format, quiet, config, select, ignore, no_cache, cache_dir) =
        match Cli::parse().command {
            Command::Completions { shell } => {
                clap_complete::aot::generate(
                    shell,
                    &mut Cli::command(),
                    "pysculpt",
                    &mut io::stdout(),
                );
                return Ok(ExitCode::SUCCESS);
            }
            Command::InstallCompletions { shell, yes } => {
                install_completions::run(shell, yes)?;
                return Ok(ExitCode::SUCCESS);
            }
            Command::Rules => {
                for rule in Rule::ALL {
                    let m = rule.metadata();
                    writeln!(
                        io::stdout().lock(),
                        "{} — {}: {}",
                        m.id,
                        m.name,
                        m.description
                    )?;
                }
                return Ok(ExitCode::SUCCESS);
            }
            Command::Explain { rule } => {
                write!(io::stdout().lock(), "{}", rule.metadata().explanation)?;
                return Ok(ExitCode::SUCCESS);
            }
            Command::Init { stdout, pyproject } => {
                init::run(stdout, pyproject)?;
                return Ok(ExitCode::SUCCESS);
            }
            Command::Clean { cache_dir } => {
                cache::clean(cache_dir.as_deref())?;
                return Ok(ExitCode::SUCCESS);
            }
            Command::Check {
                paths,
                color,
                output_format,
                quiet,
                config,
                select,
                ignore,
                no_cache,
                cache_dir,
            } => (
                paths,
                color,
                output_format,
                quiet,
                config,
                select,
                ignore,
                no_cache,
                cache_dir,
            ),
        };
    if quiet && matches!(output_format, OutputFormat::Json) {
        Cli::command()
            .error(
                clap::error::ErrorKind::ArgumentConflict,
                "--quiet cannot be used with --output-format json",
            )
            .exit();
    }
    let cwd = match std::env::current_dir().and_then(|path| path.canonicalize()) {
        Ok(cwd) => cwd,
        Err(error) => {
            if matches!(output_format, OutputFormat::Json) {
                json_reporter::failure("execution", None, &error.to_string())?;
                return Ok(ExitCode::from(2));
            }
            return Err(error);
        }
    };
    let config = match config::resolve(&cwd, config.as_deref(), select, ignore) {
        Ok(config) => config,
        Err(error) => {
            match output_format {
                OutputFormat::Text => writeln!(
                    io::stderr().lock(),
                    "{}",
                    reporter::printable(&error.to_string())
                )?,
                OutputFormat::Json => {
                    json_reporter::failure("configuration", Some(&error.path), &error.to_string())?
                }
            }
            return Ok(ExitCode::from(2));
        }
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let text = TextOutput { color, quiet };
    let cache = (!no_cache)
        .then(|| cache::Cache::open(cache_dir.as_deref(), &config))
        .flatten();
    let result = runner::check(
        &cwd,
        discovery::discover(&cwd, &paths, &config.exclusions, deadline),
        &config,
        cache.as_ref(),
        deadline,
        matches!(output_format, OutputFormat::Text).then_some(text),
    )?;
    match output_format {
        OutputFormat::Text => reporter::report(&result, text)?,
        OutputFormat::Json => json_reporter::report(&result)?,
    }
    Ok(ExitCode::from(result.exit_code()))
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        let _ = writeln!(
            io::stderr().lock(),
            "Execution error: {}",
            reporter::printable(&error.to_string())
        );
        ExitCode::from(2)
    })
}

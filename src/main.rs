mod cli;
mod config;
mod discovery;
mod init;
mod json_reporter;
mod reporter;
mod runner;

use clap::Parser;
use cli::{Cli, Command, OutputFormat, Rule};
use std::{
    io::{self, Write},
    process::ExitCode,
};

fn run() -> io::Result<ExitCode> {
    let (paths, color, output_format, config, select, ignore) = match Cli::parse().command {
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
        Command::Check {
            paths,
            color,
            output_format,
            config,
            select,
            ignore,
        } => (paths, color, output_format, config, select, ignore),
    };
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
                OutputFormat::Text => writeln!(io::stderr().lock(), "{error}")?,
                OutputFormat::Json => {
                    json_reporter::failure("configuration", Some(&error.path), &error.to_string())?
                }
            }
            return Ok(ExitCode::from(2));
        }
    };
    let result = runner::check(
        discovery::discover(&cwd, &paths, &config.exclusions),
        &config,
    );
    match output_format {
        OutputFormat::Text => reporter::report(&result, color)?,
        OutputFormat::Json => json_reporter::report(&result)?,
    }
    Ok(ExitCode::from(result.exit_code()))
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        let _ = writeln!(io::stderr().lock(), "Execution error: {error}");
        ExitCode::from(2)
    })
}

use crate::{
    cli::Color,
    runner::{Diagnostic, ErrorKind, Run},
};
use std::{
    borrow::Cow,
    env,
    io::{self, BufWriter, IsTerminal, Write},
};

#[derive(Clone, Copy)]
pub struct TextOutput {
    pub color: Color,
    pub quiet: bool,
}

fn highlight(color: Color, terminal: bool) -> (&'static str, &'static str) {
    let enabled = match color {
        Color::Always => true,
        Color::Never => false,
        Color::Auto => {
            terminal
                && env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
                && env::var_os("TERM").is_none_or(|value| value != "dumb")
        }
    };
    if enabled {
        ("\x1b[1;31m", "\x1b[0m")
    } else {
        ("", "")
    }
}

// Paths, parser messages and unnamed declarations can contain terminal controls.
pub(crate) fn printable(text: &str) -> Cow<'_, str> {
    if !text.chars().any(char::is_control) {
        return Cow::Borrowed(text);
    }
    let mut result = String::new();
    for ch in text.chars() {
        if ch.is_control() {
            result.extend(ch.escape_default());
        } else {
            result.push(ch);
        }
    }
    Cow::Owned(result)
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

pub fn diagnostics(records: &[Diagnostic], options: TextOutput) -> io::Result<()> {
    let stdout = io::stdout();
    let terminal = stdout.is_terminal();
    // Bound buffering to 8 KiB and flush at each file boundary, including on TTYs.
    let mut out = BufWriter::with_capacity(8 * 1024, stdout.lock());
    let (red, reset) = highlight(options.color, terminal);
    if options.quiet {
        write_compact_diagnostics(&mut out, records, red, reset)?;
    } else {
        write_diagnostics(&mut out, records, red, reset)?;
    }
    // Drop ignores flush errors; explicitly propagate them to the CLI (exit 2).
    out.flush()
}

fn write_diagnostics(
    out: &mut impl Write,
    records: &[Diagnostic],
    red: &str,
    reset: &str,
) -> io::Result<()> {
    for diagnostic in records {
        let decl = &diagnostic.offending;
        let prior = &diagnostic.preceding;
        write!(
            out,
            "{}:{}:{}: {red}{}{reset} '{}' ({}) must precede '{}' ({}, line {})",
            printable(&diagnostic.path.to_string_lossy()),
            decl.location.line,
            decl.location.column,
            diagnostic.rule,
            printable(&decl.name),
            decl.category.replace('-', " "),
            printable(&prior.name),
            prior.category.replace('-', " "),
            prior.location.line
        )?;
        if let Some(scope) = &diagnostic.scope {
            write!(out, " [{}]", printable(scope))?;
        }
        writeln!(out)?;
        if let Some(line) = &diagnostic.excerpt {
            writeln!(out, "  | {line}")?;
            let indent = decl.location.column - 1;
            let width = decl.range.len();
            if line.is_ascii() && !line.contains('\t') && indent + width <= line.len() {
                writeln!(out, "  | {}{}", " ".repeat(indent), "^".repeat(width))?;
            }
        }
    }
    Ok(())
}

fn write_compact_diagnostics(
    out: &mut impl Write,
    records: &[Diagnostic],
    red: &str,
    reset: &str,
) -> io::Result<()> {
    // The runner passes one file's diagnostics at a time.
    let Some(first) = records.first() else {
        return Ok(());
    };
    writeln!(out, "{}", printable(&first.path.to_string_lossy()))?;
    let mut previous = None;
    for diagnostic in records {
        let scope = diagnostic.scope.as_deref().unwrap_or("<module>");
        let rule = diagnostic.rule;
        if previous != Some((scope, rule)) {
            writeln!(out, "  [{}] {red}{rule}{reset}", printable(scope))?;
            previous = Some((scope, rule));
        }
        let decl = &diagnostic.offending;
        let prior = &diagnostic.preceding;
        writeln!(
            out,
            "  {}:{} {} ({}) before {} ({}, {})",
            decl.location.line,
            decl.location.column,
            printable(&decl.name),
            decl.category.replace('-', " "),
            printable(&prior.name),
            prior.category.replace('-', " "),
            prior.location.line
        )?;
    }
    Ok(())
}

pub fn report(run: &Run, options: TextOutput) -> io::Result<()> {
    let mut err = io::stderr().lock();
    let (red, reset) = highlight(options.color, err.is_terminal());
    for error in &run.errors {
        let kind = match error.kind {
            ErrorKind::Budget => "Execution",
            ErrorKind::Discovery => "Discovery",
            ErrorKind::Read => "Read",
            ErrorKind::Parse => "Parse",
            ErrorKind::Encoding => "Encoding",
            ErrorKind::File => "File",
        };
        write!(err, "{}", printable(&error.path.to_string_lossy()))?;
        if let Some((_, loc)) = &error.position {
            write!(err, ":{}:{}", loc.line, loc.column)?;
        }
        write!(
            err,
            ": {red}{kind} error{reset}: {}",
            printable(&error.message)
        )?;
        if error.kind == ErrorKind::Parse {
            write!(err, "; structural checks skipped for this file")?;
        }
        writeln!(err)?;
    }
    if options.quiet {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    if run.discovered == 0 && run.errors.is_empty() {
        return writeln!(out, "No Python files found.");
    }
    let failed = run.discovered - run.checked;
    if failed > 0 {
        writeln!(
            out,
            "Checked {} of {} Python files.",
            run.checked, run.discovered
        )?;
    } else {
        writeln!(
            out,
            "Checked {} Python file{}.",
            run.checked,
            plural(run.checked)
        )?;
    }
    let violations = run.violation_count;
    if violations > 0 {
        writeln!(out, "Found {violations} violation{}.", plural(violations))?;
    }
    if failed > 0 {
        writeln!(out, "Failed to process {failed} file{}.", plural(failed))?;
    }
    if !run.errors.is_empty() {
        writeln!(
            out,
            "{} processing error{}.",
            run.errors.len(),
            plural(run.errors.len())
        )?;
    } else if violations == 0 {
        writeln!(out, "All checks passed!")?;
    }
    Ok(())
}

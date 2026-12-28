use crate::cli::{Rule, RuleFlags};
use pysculpt::Span;
use ruff_source_file::LineRanges;
use ruff_text_size::TextSize;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize, Serialize)]
pub(crate) struct Suppressions {
    file: RuleFlags,
    // The lexer emits at most one comment per physical line, in source order.
    lines: Vec<(usize, RuleFlags)>,
}

impl Suppressions {
    pub(crate) fn add_comment(&mut self, source: &str, range: Span, header: bool) {
        let start = range.start;
        let Some(rules) = directive(&source[range]) else {
            return;
        };
        let offset = TextSize::try_from(start).expect("source fits in a TextSize");
        let line = source.line_start(offset);
        let prefix = &source[usize::from(line)..start];
        if header && prefix.is_empty() {
            for rule in Rule::ALL {
                self.file[rule.index()] |= rules[rule.index()];
            }
        } else if !prefix.trim_matches([' ', '\t', '\x0c']).is_empty() {
            let line = if line == source.bom_start_offset() {
                0
            } else {
                usize::from(line)
            };
            self.lines.push((line, rules));
        }
    }

    pub(crate) fn hides(&self, rule: Rule, line: impl FnOnce() -> usize) -> bool {
        let index = rule.index();
        self.file[index]
            || (!self.lines.is_empty()
                && self
                    .lines
                    .binary_search_by_key(&line(), |&(start, _)| start)
                    .is_ok_and(|entry| self.lines[entry].1[index]))
    }
}

fn directive(comment: &str) -> Option<RuleFlags> {
    let tail = comment
        .strip_prefix('#')?
        .trim_start()
        .strip_prefix("pysculpt:")?;
    let tail = tail.trim_start().strip_prefix("noqa")?.trim();
    if tail.is_empty() {
        return Some([true; Rule::ALL.len()]);
    }
    let mut rules = RuleFlags::default();
    for code in tail.strip_prefix(':')?.split(',').map(str::trim) {
        if let Some(rule) = Rule::parse(code) {
            rules[rule.index()] = true;
        } else if !code.starts_with(|c: char| c.is_ascii_alphabetic())
            || !code.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return None;
        }
    }
    rules.into_iter().any(|ignored| ignored).then_some(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives_accept_registered_codes_and_reject_malformed_lists() {
        for (comment, expected) in [
            ("# pysculpt: noqa", Some([true, true])),
            ("#pysculpt:noqa:PSC001", Some([true, false])),
            ("# pysculpt: noqa: PSC002, PSC001", Some([true, true])),
            ("# pysculpt: noqa: PSC002, PSC002", Some([false, true])),
            (
                "# pysculpt: noqa: E501, UNKNOWN, PSC001, PSC999",
                Some([true, false]),
            ),
            ("# pysculpt: noqa: E501, PSC999", None),
            ("# pysculpt: noqa:", None),
            ("# pysculpt: noqa: PSC001,", None),
            ("# pysculpt: noqa: ,PSC001", None),
            ("# pysculpt: noqa: PSC001,,PSC002", None),
            ("# pysculpt: noqa: PSC001 PSC002", None),
            ("# pysculpt: noqa: PSC001, !PSC002", None),
            ("# pysculpt: noqalike", None),
            ("# pysculpt: noqa because", None),
            ("# noqa", None),
            ("# noqa: PSC001", None),
            ("# ruff: noqa", None),
            ("# flake8: noqa", None),
        ] {
            assert_eq!(directive(comment), expected, "{comment}");
        }
    }
}

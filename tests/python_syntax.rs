//! These are parser inputs, never executed by the distribution test interpreters.
use pysculpt::{ModuleCategory, ProcessingError, analyze};

fn assert_function(source: &str) {
    let scope = analyze("syntax.py", source.as_bytes()).expect("pinned Ruff syntax contract");
    let function = scope.elements.last().unwrap();
    assert_eq!(function.category, Some(ModuleCategory::PublicFunctions));
    assert_eq!(function.name.as_deref(), Some("feature"));
    assert_eq!(&source[function.diagnostic.clone()], "def feature");
}

#[test]
fn python39_relaxed_decorators_and_context_managers() {
    assert_function(include_str!("fixtures/python_syntax/py39.py"));
}

#[test]
fn python310_structural_pattern_matching() {
    assert_function(include_str!("fixtures/python_syntax/py310.py"));
}

#[test]
fn python311_exception_groups_and_starred_types() {
    assert_function(include_str!("fixtures/python_syntax/py311.py"));
}

#[test]
fn python312_type_parameters_aliases_and_fstrings() {
    let source = include_str!("fixtures/python_syntax/py312.py");
    assert_function(source);
    let scope = analyze("syntax.py", source.as_bytes()).unwrap();
    assert_eq!(
        scope.elements[0].category,
        Some(ModuleCategory::TypeAliases)
    );
}

#[test]
fn python313_type_parameter_defaults() {
    assert_function(include_str!("fixtures/python_syntax/py313.py"));
}

#[test]
fn python314_templates_and_unparenthesized_exceptions() {
    assert_function(include_str!("fixtures/python_syntax/py314.py"));
}

#[test]
fn python315_lazy_imports_unpacking_and_signed_patterns() {
    let source = include_str!("fixtures/python_syntax/py315.py");
    assert_function(source);
    let scope = analyze("syntax.py", source.as_bytes()).unwrap();
    assert_eq!(scope.elements[0].category, Some(ModuleCategory::Imports));
    assert_eq!(scope.elements[1].category, Some(ModuleCategory::Imports));
}

#[test]
fn malformed_modern_syntax_is_a_processing_error() {
    for source in [
        "type Alias[T = ] = list[T]\n",
        "def feature():\n    return t'{value'\n",
        "lazy from import item\n",
        "values = [**item for item in rows]\n",
    ] {
        assert!(
            matches!(
                analyze("invalid.py", source.as_bytes()),
                Err(ProcessingError::Syntax { .. })
            ),
            "accepted malformed syntax: {source}"
        );
    }
}

#[test]
fn lazy_future_imports_are_syntax_errors_in_every_statement_body() {
    // CPython 3.15 ast.parse rejects these before bytecode compilation.
    for (prefix, suffix, indent) in [
        ("", "", ""),
        ("def f():\n", "", "    "),
        ("async def f():\n", "", "    "),
        ("class C:\n", "", "    "),
        ("if flag:\n", "", "    "),
        ("if flag:\n    pass\nelif other:\n", "", "    "),
        ("if flag:\n    pass\nelse:\n", "", "    "),
        ("for item in items:\n", "", "    "),
        ("for item in items:\n    pass\nelse:\n", "", "    "),
        ("while flag:\n", "", "    "),
        ("while flag:\n    pass\nelse:\n", "", "    "),
        ("with manager:\n", "", "    "),
        ("try:\n", "\nexcept Exception:\n    pass", "    "),
        ("try:\n    pass\nexcept Exception:\n", "", "    "),
        ("try:\n    pass\nexcept* Exception:\n", "", "    "),
        (
            "try:\n    pass\nexcept Exception:\n    pass\nelse:\n",
            "",
            "    ",
        ),
        ("try:\n    pass\nfinally:\n", "", "    "),
        ("match value:\n    case _:\n", "", "        "),
        (
            "def f():\n    class C:\n        if flag:\n",
            "",
            "            ",
        ),
    ] {
        for statement in [
            "lazy from __future__ import annotations",
            "lazy from __future__ import (annotations)",
            "lazy from __future__ import annotations, division",
            "lazy from __future__ import (\n    annotations, # comment\n    division,\n)",
            "lazy from __future__ \\\n    import annotations",
        ] {
            let statement = statement
                .lines()
                .map(|line| format!("{indent}{line}"))
                .collect::<Vec<_>>()
                .join("\n");
            let source = format!("{prefix}{statement}{suffix}\n");
            assert_eq!(
                analyze("invalid.py", source.as_bytes()),
                Err(ProcessingError::Syntax {
                    message: "lazy from __future__ import is not allowed".into(),
                    range: prefix.len() + indent.len()..prefix.len() + statement.len(),
                }),
                "{source}"
            );
        }
    }
}

#[test]
fn lazy_future_validation_preserves_controls_and_compiler_only_errors() {
    for source in [
        "from __future__ import annotations\n",
        "lazy import math\n",
        "lazy from typing import Any\n",
        "lazy import __future__\n",
        "lazy from .__future__ import annotations\n",
        "lazy from __future__.helpers import annotations\n",
        "lazy = 42\n",
        "# lazy from __future__ import annotations\n",
        "text = 'lazy from __future__ import annotations'\n",
        // ast.parse accepts these; only compilation rejects them.
        "def f():\n    lazy import math\n",
        "class C:\n    lazy import math\n",
        "try:\n    lazy import math\nexcept ImportError:\n    pass\n",
        "lazy from math import *\n",
        "return\n",
        "break\n",
        "continue\n",
        "nonlocal missing\n",
        "await f()\n",
        "x = 1\nfrom __future__ import annotations\n",
    ] {
        assert!(analyze("control.py", source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn lazy_future_error_uses_original_utf8_bytes_and_first_statement_range() {
    for prefix in ["", "\u{feff}", "# café\r\n", "# café\r", "# café\n"] {
        let statement = "lazy from __future__ import annotations";
        let source = format!("{prefix}{statement}; {statement}\n");
        assert_eq!(
            analyze("invalid.py", source.as_bytes()),
            Err(ProcessingError::Syntax {
                message: "lazy from __future__ import is not allowed".into(),
                range: prefix.len()..prefix.len() + statement.len(),
            })
        );
    }

    let source = concat!(
        "if condition:\n",
        "    lazy from __future__ import annotations\n",
        "\n",
        "lazy from __future__ import annotations\n",
    );
    assert_eq!(
        analyze("invalid.py", source.as_bytes()),
        Err(ProcessingError::Syntax {
            message: "lazy from __future__ import is not allowed".into(),
            range: 18..57,
        }),
        "the first nested statement must take precedence over the later module statement"
    );
}

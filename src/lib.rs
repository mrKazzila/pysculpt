//! Read-only structural classification and order checking for Python modules.
mod bindings;
mod classify;
mod model;
mod order;
mod parser;
mod recognition;
pub use model::*;
pub use order::*;
pub use parser::{MAX_SOURCE_BYTES, ProcessingError};

/// Parse and classify a complete file. Use the path or another stable identifier as the module name.
///
/// Analysis runs in the caller’s process. Source and complexity limits apply, but
/// integrations requiring memory or time limits must enforce them externally.
pub fn analyze(module_name: &str, source: &[u8]) -> Result<Scope<ModuleCategory>, ProcessingError> {
    let parsed = parser::parse(source)?;
    Ok(classify::module(module_name, source.len(), &parsed))
}

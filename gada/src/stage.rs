//! The [`Stage`] contract between code producers and the runtime.
//!
//! The blanket implementation for strings runs [`rewrite_source`]: a pure
//! source-to-source pass (no engine involved) that wraps a user *script*
//! into a single completion-value object `{ __return, exports }`. The worker
//! reads `__return` as the eval result and `exports` as the collected
//! top-level bindings, so no ESM module support is needed in the engines.

use std::collections::HashSet;
use std::fmt;

use oxc::allocator::Allocator;
use oxc::ast::ast::{BindingPattern, Statement};
use oxc::codegen::Codegen;
use oxc::diagnostics::Diagnostics;
use oxc::parser::Parser;
use oxc::span::SourceType;

/// Syntax errors reported while rewriting a source string.
#[derive(Debug)]
pub struct RewriteError(pub Diagnostics);

impl fmt::Display for RewriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for diagnostic in self.0.iter() {
            if !first {
                f.write_str("; ")?;
            }
            first = false;
            write!(f, "{}", diagnostic.message)?;
        }
        if first {
            f.write_str("syntax error")?;
        }
        Ok(())
    }
}

impl std::error::Error for RewriteError {}

/// The rewritten script source plus the metadata gathered while rewriting.
#[derive(Debug, Clone)]
pub struct RewriteResult {
    /// `freeze prologue + user code + trailing { __return, exports } object`.
    pub code: String,
    /// Collected top-level export names in first-occurrence order, deduplicated.
    /// `__return` is appended when the trailing expression was captured.
    pub exports: Vec<String>,
    /// Built-in object paths for which a `try { Object.freeze(...) } catch` was injected.
    pub frozen: Vec<String>,
}

/// Built-ins frozen unless the caller supplies an explicit list.
const DEFAULT_FREEZE_LIST: &[&str] = &[
    "Array",
    "Array.prototype",
    "Object",
    "Object.prototype",
    "Date",
    "Math",
    "JSON",
    "Number",
    "String",
    "Boolean",
    "RegExp",
    "Error",
    "Promise",
];

fn push_unique(name: &str, names: &mut Vec<String>, seen: &mut HashSet<String>) {
    if seen.insert(name.to_string()) {
        names.push(name.to_string());
    }
}

/// Recursively expand one binding pattern into the identifiers it binds.
///
/// Covers plain bindings, object patterns (including nested patterns and
/// rest), array patterns (including holes and rest) and default values.
fn collect_binding_names(
    pattern: &BindingPattern<'_>,
    names: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    match pattern {
        BindingPattern::BindingIdentifier(id) => push_unique(id.name.as_str(), names, seen),
        BindingPattern::ObjectPattern(object) => {
            for property in &object.properties {
                collect_binding_names(&property.value, names, seen);
            }
            if let Some(rest) = &object.rest {
                collect_binding_names(&rest.argument, names, seen);
            }
        }
        BindingPattern::ArrayPattern(array) => {
            for element in array.elements.iter().flatten() {
                collect_binding_names(element, names, seen);
            }
            if let Some(rest) = &array.rest {
                collect_binding_names(&rest.argument, names, seen);
            }
        }
        BindingPattern::AssignmentPattern(assignment) => {
            // `let {a = 1} = x` / `let [a = 1] = y`: only the left side binds.
            collect_binding_names(&assignment.left, names, seen);
        }
    }
}

/// Inspect one *direct* child of `Program.body`; never descends into a
/// function body, class body or block scope.
fn collect_declaration_names(
    statement: &Statement<'_>,
    names: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    match statement {
        Statement::VariableDeclaration(declaration) => {
            for declarator in &declaration.declarations {
                collect_binding_names(&declarator.id, names, seen);
            }
        }
        Statement::FunctionDeclaration(function) => {
            if let Some(id) = &function.id {
                push_unique(id.name.as_str(), names, seen);
            }
        }
        Statement::ClassDeclaration(class) => {
            if let Some(id) = &class.id {
                push_unique(id.name.as_str(), names, seen);
            }
        }
        _ => {}
    }
}

/// Rewrite a JavaScript **script** into an engine-neutral script whose
/// completion value is a metadata object.
///
/// The input is parsed as a script (`SourceType::script()`), so ESM syntax
/// such as `import` / `export` is a syntax error and is returned to the
/// caller unchanged. The output consists of, in order:
///
/// 1. a prologue of `try { Object.freeze(path); } catch (_) {}` lines;
/// 2. the user code, with a trailing expression statement **removed** so its
///    side effects run exactly once;
/// 3. a final expression statement evaluating to
///    `({ __return: <expr>, exports: { name: name, ... } })`.
///
/// `Script::run()` returns that last object as the completion value, so the
/// worker can read `__return` (the trailing expression's value, or
/// `undefined`) and `exports` (all collected top-level bindings) without
/// any ESM module support. `freeze_list` selects the built-ins to freeze:
/// `None` uses [`DEFAULT_FREEZE_LIST`], `Some(&[])` disables freezing.
fn rewrite_source(code: &str, freeze_list: Option<&[&str]>) -> Result<RewriteResult, RewriteError> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::script()).parse();
    if parsed.fatal_error || parsed.diagnostics.has_errors() {
        return Err(RewriteError(parsed.diagnostics));
    }
    let program = parsed.program;

    // Rule 1: only direct children of Program.body.
    let mut declarations = Vec::new();
    let mut seen = HashSet::new();
    for statement in &program.body {
        collect_declaration_names(statement, &mut declarations, &mut seen);
    }

    // Rule 2: freeze prologue, one independently guarded statement per path.
    let freeze_paths = freeze_list.unwrap_or(DEFAULT_FREEZE_LIST);
    let mut output = String::new();
    for path in freeze_paths {
        output.push_str("try { Object.freeze(");
        output.push_str(path);
        output.push_str("); } catch (_) {}\n");
    }

    // Rule 3: a trailing expression statement becomes the `__return` value.
    // `empty`, declarations, control-flow statements, etc. yield `undefined`.
    let mut return_expression = String::from("undefined");
    let mut body_end = code.len();
    if let Some(Statement::ExpressionStatement(expression)) = program.body.last() {
        let mut codegen = Codegen::new().with_source_text(code);
        codegen.print_expression(&expression.expression);
        return_expression = codegen.into_source_text();
        // Replace the original expression statement so side effects run once.
        body_end = expression.span.start as usize;
    }

    output.push_str(&code[..body_end]);
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }

    // Rule 1 metadata: __return is reported alongside the declarations.
    let mut exports = declarations.clone();
    if program.body.last().is_some_and(|s| matches!(s, Statement::ExpressionStatement(_))) {
        push_unique("__return", &mut exports, &mut seen);
    }

    // Trailing completion object. A leading `;` guards against ASI hazards
    // when the user code's last line ends without a semicolon.
    output.push_str(";({ __return: (");
    output.push_str(&return_expression);
    output.push_str("), exports: { ");
    for (index, name) in declarations.iter().enumerate() {
        if index > 0 {
            output.push_str(", ");
        }
        output.push_str(name);
        output.push_str(": ");
        output.push_str(name);
    }
    output.push_str(" } });\n");

    Ok(RewriteResult {
        code: output,
        exports,
        frozen: freeze_paths.iter().map(|path| (*path).to_string()).collect(),
    })
}

/// An operation the worker performs for one chunk contributed by a
/// [`Stage`]. More variants (e.g. compile-only, module import) can be
/// added later; workers match exhaustively.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageOperation<'a> {
    /// Compile and run the code chunk.
    RunCode(&'a str),
    /// Update the listed top-level `globalThis` bindings.
    UpdateGlobal(Vec<String>),
    /// Update the whole `globalThis` state.
    UpdateGlobalAll,
    /// Replay the whole `globalThis` state.
    ReplayGlobalAll,
}

/// A unit of work the worker can compile and run.
///
/// A stage contributes one or more [`StageOperation`]s; the worker
/// performs them in order. Plain strings implement it automatically —
/// that is the default stage 0, so the runtime can be used without any
/// preprocessor crate.
///
/// The multi-stage preprocessor in the `gada-preprocessor` crate
/// implements it for its `stage1` / `stage2` / `stage3` analyses.
pub trait Stage {
    /// Returns the stage identifier (`0` for raw source strings).
    fn stage(&self) -> u8;

    // /// The load stage: hands the compiled code over to a worker for processing.
    // fn load<W: Worker + ?Sized>(&self, worker: &mut W);
    /// The operations this stage contributes; each operation is
    /// performed (compiled, and later run) separately.
    fn get_operations(&self) -> impl Iterator<Item = StageOperation<'_>>;
}

impl<T: AsRef<str>> Stage for T {
    /// Default implementation of the blanket impl: always returns 0.
    fn stage(&self) -> u8 {
        0
    }

    /// Evaluating a plain string is a three-step pipeline: replay the
    /// tracked `globalThis` state, run the (rewritten) code, then update
    /// only the top-level bindings that the rewrite collected. The rewrite
    /// is a pure source transform: syntax errors are surfaced to the caller
    /// rather than silently falling back to raw code.
    fn get_operations(&self) -> impl Iterator<Item = StageOperation<'_>> {
        let rewritten = rewrite_source(self.as_ref(), None)
            .unwrap_or_else(|error| panic!("failed to rewrite source: {}", error));
        // `__return` is completion metadata, not a global binding.
        let globals = rewritten
            .exports
            .into_iter()
            .filter(|name| name != "__return")
            .collect();
        let leaked: &'static str = Box::leak(rewritten.code.into_boxed_str());
        // `IntoIterator::into_iter` to get by-value iteration (array
        // method-call syntax yields references before edition 2021).
        IntoIterator::into_iter([
            StageOperation::ReplayGlobalAll,
            StageOperation::RunCode(leaked),
            StageOperation::UpdateGlobal(globals),
        ])
    }
}

#[cfg(test)]
mod tests;

use super::*;

#[test]
fn trailing_expression_becomes_return_value() {
    let result = rewrite_source("1 + 1", None).unwrap();
    assert!(result
        .code
        .contains("({ __return: (1 + 1), exports: {  } })"));
    assert_eq!(result.exports, ["__return"]);
}

#[test]
fn declarations_are_collected_and_trailing_declaration_has_undefined_return() {
    let result = rewrite_source("let a = 1;", None).unwrap();
    assert_eq!(result.exports, ["a"]);
    assert!(result
        .code
        .contains("({ __return: (undefined), exports: { a: a } })"));
}

#[test]
fn declarations_plus_trailing_expression() {
    let result = rewrite_source("let a = 1;\na + 41", None).unwrap();
    assert_eq!(result.exports, ["a", "__return"]);
    assert!(result
        .code
        .contains("({ __return: (a + 41), exports: { a: a } })"));
}

#[test]
fn destructuring_is_fully_expanded_in_order() {
    let code = r#"
        let {a, b: c, ...rest} = x;
        let [p, , q = 1] = y;
        let {d: {e}} = z;
        function f() {}
        class G {}
        let a = 2;
    "#;
    let result = rewrite_source(code, None).unwrap();
    assert_eq!(result.exports, ["a", "c", "rest", "p", "q", "e", "f", "G"]);
    assert!(result
        .code
        .contains("a: a, c: c, rest: rest, p: p, q: q, e: e, f: f, G: G"));
}

#[test]
fn block_scoped_bindings_are_not_collected() {
    let result = rewrite_source("if (true) { let inner = 1; } let outer = 2;", None).unwrap();
    assert_eq!(result.exports, ["outer"]);
}

#[test]
fn empty_statement_and_empty_source_have_undefined_return() {
    for code in [";", "let a = 1;;", ""] {
        let result = rewrite_source(code, None).unwrap();
        assert!(
            result.code.contains("({ __return: (undefined)"),
            "{:?}",
            code
        );
    }
}

#[test]
fn freeze_list_controls_prologue_and_metadata() {
    assert_eq!(rewrite_source("1", None).unwrap().frozen.len(), 13);
    let none = rewrite_source("1", Some(&[])).unwrap();
    assert!(none.frozen.is_empty());
    assert!(!none.code.contains("Object.freeze"));
    let custom = rewrite_source("1", Some(&["Math", "JSON"])).unwrap();
    assert_eq!(custom.frozen, ["Math", "JSON"]);
    assert_eq!(custom.code.matches("try { Object.freeze(").count(), 2);
    assert!(custom
        .code
        .contains("try { Object.freeze(Math); } catch (_) {}"));
}

#[test]
fn esm_input_is_a_syntax_error() {
    assert!(rewrite_source("import x from 'y';", None).is_err());
    assert!(rewrite_source("export const a = 1;", None).is_err());
}

#[test]
fn trailing_expression_is_removed_from_user_body() {
    let result = rewrite_source("let a = 1; a + 41", None).unwrap();
    assert!(!result.code.contains("a + 41;"));
    assert!(result.code.contains("a + 41)"));
}

#[test]
fn freeze_runs_before_completion_object() {
    let result = rewrite_source("let a = 1; a + 41", None).unwrap();
    let freeze = result.code.find("try { Object.freeze(Array)").unwrap();
    let capture = result.code.find("({ __return").unwrap();
    assert!(freeze < capture);
}

#[test]
fn operations_update_only_collected_globals() {
    let operations: Vec<_> = "let a = 1; a + 41".get_operations().collect();
    assert!(matches!(&operations[0], StageOperation::ReplayGlobalAll));
    assert!(matches!(&operations[1], StageOperation::RunCode(_)));
    match &operations[2] {
        StageOperation::UpdateGlobal(names) => {
            assert_eq!(names, &["a".to_string()]);
        }
        other => panic!("unexpected operation: {:?}", other),
    }
}

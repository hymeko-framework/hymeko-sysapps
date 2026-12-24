use hymeko_sysapps::{query, rewrite};

macro_rules! example {
    ($name:literal) => {
        include_str!(concat!("../book/src/examples/", $name, ".hymeko"))
    };
}
const HOST: &str = example!("host");
const CHECK: &str = example!("investigate");
const RESULT: &str = "?busy = 920, ?cores = 0.92, ?elapsed = 1000, ?job = export_job, ?launcher = runner, ?process = encoder";

#[test]
fn published_listings_match_executable_files() {
    let chapters = [
        (include_str!("../book/src/model.md"), &["host"][..]),
        (
            include_str!("../book/src/paths.md"),
            &["spawn", "chain", "reachable"][..],
        ),
        (
            include_str!("../book/src/evidence.md"),
            &["load", "investigate"][..],
        ),
        (
            include_str!("../book/src/rules.md"),
            &["mark", "inspect"][..],
        ),
    ];
    for (chapter, examples) in chapters {
        let text = chapter.replace("\r\n", "\n");
        for name in examples {
            let source =
                std::fs::read_to_string(format!("book/src/examples/{name}.hymeko")).unwrap();
            assert!(
                text.contains(source.replace("\r\n", "\n").trim()),
                "stale listing: {name}"
            );
        }
    }
}

#[test]
fn direction_join_and_reachability() {
    assert_eq!(
        query(HOST, example!("spawn")).unwrap(),
        "?child = encoder, ?parent = runner\n?child = indexer, ?parent = runner\n?child = runner, ?parent = editor"
    );
    assert_eq!(
        query(HOST, example!("chain")).unwrap(),
        "?leaf = encoder, ?middle = runner, ?root = editor\n?leaf = indexer, ?middle = runner, ?root = editor"
    );
    assert_eq!(
        query(HOST, example!("reachable")).unwrap(),
        "?descendant = encoder\n?descendant = indexer\n?descendant = runner"
    );
    let reversed = HOST.replace("(+ editor, - runner)", "(- editor, + runner)");
    assert_eq!(query(&reversed, example!("chain")).unwrap(), "(no matches)");
}

#[test]
fn two_busy_windows_but_only_one_lacks_progress() {
    assert_eq!(
        query(HOST, example!("load")).unwrap(),
        "?busy = 1350, ?cores = 1.35, ?elapsed = 1000, ?job = search_job, ?process = indexer\n?busy = 920, ?cores = 0.92, ?elapsed = 1000, ?job = export_job, ?process = encoder"
    );
    assert_eq!(query(HOST, CHECK).unwrap(), RESULT);
    let moving = format!("{HOST}\n@frame <progress> {{ (+ video); }}");
    assert_eq!(query(&moving, CHECK).unwrap(), "(no matches)");
    let swapped = HOST.replace("(+ catalog)", "(+ video)");
    let row = query(&swapped, CHECK).unwrap();
    assert!(row.ends_with("?process = indexer") && row.lines().count() == 1);
}

#[test]
fn threshold_is_strict_and_incidence_order_matters() {
    let at_limit = HOST.replace("920", "800");
    assert_eq!(query(&at_limit, CHECK).unwrap(), "(no matches)");
    let different_roles = HOST.replace("+ encoder, + cpu", "+ cpu, + encoder");
    assert_eq!(query(&different_roles, CHECK).unwrap(), "(no matches)");
}

#[test]
fn rewrite_adds_one_inspection_and_preserves_input_evidence() {
    let inspect = example!("inspect");
    assert_eq!(query(HOST, inspect).unwrap(), "(no matches)");
    let result = rewrite(HOST, example!("mark")).unwrap();
    assert_eq!(
        query(&result, inspect).unwrap(),
        "?job = export_job, ?process = encoder"
    );
    assert_eq!(query(&result, CHECK).unwrap(), RESULT);
    let quiet = HOST.replace("920", "400");
    let result = rewrite(&quiet, example!("mark")).unwrap();
    assert_eq!(query(&result, inspect).unwrap(), "(no matches)");
}

#[test]
fn a_parse_error_is_distinct_from_zero_results() {
    assert!(query(HOST, "q {} ^@broken {").is_err());
    assert!(query("bad {", CHECK).is_err());
}

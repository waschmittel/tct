use std::path::Path;

/// CLI errors propagate to `main`'s single exit point, which prints the one
/// sanitized `Error:` line; an exit anywhere else skips it (and any cleanup
/// the caller would run).
#[test]
fn only_main_exits_the_process() {
    let needle = concat!("process", "::exit");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    let mut dirs = vec![src.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path != src.join("main.rs")
                && path.extension().is_some_and(|e| e == "rs")
                && std::fs::read_to_string(&path).unwrap().contains(needle)
            {
                offenders.push(path);
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "{needle} outside main.rs: {offenders:?}"
    );
}

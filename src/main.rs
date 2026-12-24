use std::{env, fs, process::ExitCode};

fn run() -> Result<String, String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let read = |file: &str| fs::read_to_string(file).map_err(|e| format!("{file}: {e}"));
    match args.as_slice() {
        [] => hymeko_sysapps::query(
            include_str!("../book/src/examples/host.hymeko"),
            include_str!("../book/src/examples/investigate.hymeko"),
        ),
        [op, host, pattern] if op == "query" => {
            hymeko_sysapps::query(&read(host)?, &read(pattern)?)
        }
        [op, host, rule] if op == "rewrite" => hymeko_sysapps::rewrite(&read(host)?, &read(rule)?),
        _ => Err("Usage: hymeko-sysapps [query|rewrite HOST.hymeko PATTERN.hymeko]".into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

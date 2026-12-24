# Run the examples locally

Use a recent stable Rust toolchain with Cargo and Git. The first build
downloads the public dependencies pinned in `Cargo.lock`.

```sh
git clone https://github.com/hymeko-framework/hymeko-sysapps.git
cd hymeko-sysapps
cargo run --locked
cargo test --locked
```

Running without arguments evaluates **Busy without progress** on the
embedded example. With two source paths you can change either input.

```sh
cargo run --locked -- query book/src/examples/host.hymeko book/src/examples/chain.hymeko
cargo run --locked -- rewrite book/src/examples/host.hymeko book/src/examples/mark.hymeko
```

The second command prints the rewritten host to standard output. The CLI
does not overwrite either input. It sorts result lines for comparison.
`(no matches)` means the query ran successfully and produced no bindings.
A parsing or compilation error yields a failing exit status.

## Where the work happens

| Step | Component |
| --- | --- |
| Parse and compile both inputs | [HyMeKo Core](https://github.com/hymeko-framework/core) |
| Read declarations and signed incidences | Core's `ProgramView` |
| Build the pattern and find bindings | [Transformation](https://github.com/hymeko-framework/transformation), `PatternQuery` and `Matcher` |
| Apply a rewrite to a source snapshot | `RuleStage` and `SourceRewrite` |
| Format rows and present results | SysApps CLI or browser worker |

The native and browser builds call the same Rust functions. A browser
worker isolates each run and the page stops long-running examples.
The lab is designed for small graphs. The matcher enumerates results, so
many independent patterns can produce a large set of bindings.

See the [repository build instructions](https://github.com/hymeko-framework/hymeko-sysapps#build-the-book)
to run the interactive edition locally.

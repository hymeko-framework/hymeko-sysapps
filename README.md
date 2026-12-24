# HyMeKo SysApps

**[Kanshi for Windows](kanshi/README.md)** is a native Rust process monitor.
It samples Windows counters, tracks CPU and memory, displays process trees,
and runs HyMeKo patterns on a local snapshot.

**[Szimat for Windows](szimat/README.md)** explores disk usage with an
expandable folder tree, a proportional treemap and a largest-files search.

## The interactive book

**Which busy process deserves a closer look?** An indexer uses 1.35 CPU
cores and reports progress. An encoder uses 0.92 cores and stays silent.
A HyMeKo pattern finds the encoder, its launcher and the affected export job.

[Read the book](book/src/SUMMARY.md) · [Explore the examples](book/src/examples) · [Run the lab locally](#build-the-book)

This repository teaches system diagnostics with signed hypergraphs. It
contains a native Rust CLI and an interactive mdBook. Both call the public
[HyMeKo Core](https://github.com/hymeko-framework/core) and
[Transformation](https://github.com/hymeko-framework/transformation)
libraries. All input data is synthetic. The examples never read your
process table or stop a running process.

## A pattern you can run

```text
query {}
cpu {}
^@parent <spawn> { (+ ?launcher, - ?process); }
^@window <sample> {
    cpu_ms ?busy; wall_ms ?elapsed;
    (+ ?process, + cpu, - ?job);
}
!^@signal <progress> { (+ window); }
?cores = (?busy / ?elapsed);
^check (?cores > 0.8);
```

The two edges share `?process`. The negative condition excludes a sample
when a progress edge points to that very window. The final check keeps
processes that used more than 0.8 average cores. Missing telemetry warrants
investigation. It cannot prove a hang.

From the repository root, with stable Rust and Git installed, run

```sh
cargo run --locked
cargo test --locked
```

Expected output from the first command

```text
?busy = 920, ?cores = 0.92, ?elapsed = 1000, ?job = export_job, ?launcher = runner, ?process = encoder
```

Try adding `@frame <progress> { (+ video); }` to a copy of the
[host](book/src/examples/host.hymeko). Pass the edited file to
`cargo run --locked -- query HOST.hymeko book/src/examples/investigate.hymeko`.
The result should now be empty.

## Read the book

| Chapter | Question |
| --- | --- |
| [The missing progress event](book/src/lab.md) | Why inspect a less busy process? |
| [Signed incidence](book/src/model.md) | How can an edge refer to another edge? |
| [Process trees](book/src/paths.md) | How do shared variables and transitive closure differ? |
| [Negative conditions](book/src/evidence.md) | What does the absence of a match tell us? |
| [Rewriting](book/src/rules.md) | Can a match create new evidence for a second query? |
| [Native execution](book/src/running.md) | Where do compilation and matching happen? |
| [Sampler design](book/src/sampling.md) | What would a live collector have to guarantee? |

## Build the book

Install [mdBook 0.5.4](https://github.com/rust-lang/mdBook/releases/tag/v0.5.4)
and [wasm-bindgen CLI 0.2.127](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.127)
on your PATH. Match the CLI version to the Rust dependency in `Cargo.lock`.
From the repository root, run

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --target wasm32-unknown-unknown --lib --release
wasm-bindgen --target web --out-dir book/src/pkg --out-name sysapps --no-typescript target/wasm32-unknown-unknown/release/hymeko_sysapps.wasm
mdbook build book
python -m http.server 8000 --bind 127.0.0.1 --directory site
```

Open [the local book](http://127.0.0.1:8000/). The lab runs each query
in a dedicated browser worker. The static chapters can also be read on
GitHub. The interactive edition needs an HTTP server that serves WebAssembly.

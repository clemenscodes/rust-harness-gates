# rust-harness-gates

The gates every repository of the Rust harness shares: rules and words as data, and one small
program that reads them. A repository links this crate and contains no copy of a gate.

## The data

| File | What it states |
|---|---|
| `rules/*.yml` | The rules of the syntax of Rust, Nix, shell and Python, as [ast-grep](https://ast-grep.github.io) reads them. The name of the file is the gate. |
| `words.toml` | The words no text and no name may contain, by the kind of the name and the position of the word. |
| `layers.toml` | The layers, from the innermost to the outermost. |
| `languages/*.txt` | The names foreign crates and the standard library declare. |
| `commands.toml` | The foreign programs that judge the tree: `nixfmt`, `statix`, `deadnix`, `shellcheck`, `rustfmt` and `mdbook`. |

A rule applies to production code. `metadata.tests: true` applies it to tests too, and
`metadata.unit: true` exempts the crates that `.config/nextest.toml` excludes as end-to-end tests.

## The gates in `src`

What compares several files is no pattern, so it is code: the vocabulary and its unused terms, verbs,
the layers, the adapters, the graph of the crates, siblings, double exports, the books, the pipeline,
the outputs of the flake, the coverage and the message of a commit.

## The program

```
gates check              judge the tree in the current directory
gates book               print the book of terms of every crate
gates coverage <crate>   run the tests of a crate and judge the regions they reach,
                         with every further argument passed to cargo
gates coverage <crate> --program <path>
                         judge as well what the tests reach in a program they start,
                         built ahead with the same instrumentation
gates coverage <crate> --test-crate <crate>
                         run the tests of another crate as well, such as the crate
                         whose tests start the program of this one
gates commit <file>      judge the message of a commit
```

## Usage in a repository

`gates/Cargo.toml` is a member of the workspace:

```toml
[package]
name = "gates"
version = "0.0.0"
edition = "2024"
publish = false

[[bin]]
name = "gates"
path = "src/main.rs"

[dependencies]
rust_harness_gates = { git = "ssh://git@github.com/clemenscodes/rust-harness-gates" }
```

`gates/src/main.rs` calls it:

```rust
fn main() -> std::process::ExitCode {
    rust_harness_gates::main()
}
```

`Cargo.lock` pins the commit. `cargo update --package rust_harness_gates` moves it. The repository is
private, so `.cargo/config.toml` lets Cargo fetch it through `git` and its ssh agent:

```toml
[net]
git-fetch-with-cli = true
```

### The vocabulary of a crate

`crates/<path>/vocabulary.toml` defines the terms of the crate, one line each:

```toml
"Domain Event" = "What happened in the domain, as a value."
```

`gates book` prints `docs/UBIQUITOUS_LANGUAGE.md` from it, and `gates check` refuses a book it did
not print. A crate also speaks the terms of every crate it depends on, whether that crate is in the
repository or linked from git: a linked crate brings its `vocabulary.toml` with it.

### The setting of a repository

`gates/setting.toml` is optional and contains what only this repository needs:

```toml
nouns = ["posting"]
texts = ["foo"]

[admissions]
unsafe-code = ["crates/platform/wrapper"]

[foreign_names]
"packages/git/configuration" = ["keepBackup"]

[languages]
wgpu = ["Device", "create_buffer"]
```

`nouns` ends the complaint about a noun in `-ing` or `-ed`, `texts` refuses more
words in every text, `admissions` names the paths a gate does not judge, `foreign_names` lists for
one file the exact names another program reads, although they contain a refused word, and `languages`
adds the names of a foreign crate.

A file under `tests/<suite>` of a crate is admitted where a profile of `.config/nextest.toml` selects
the suite by `binary(~<suite>)`. A crate that leaves a task of the flake out through
`workspace.inheritedTasks.exclude` of its `moon.yml` has no check of that task in the flake.

## Changing a gate

`tests/<case>/tree` contains code that breaks the rules and `tests/<case>/expectation.txt` every
finding. Break the rule there first, then change the rule, then compare the findings:

```sh
cargo nextest run
```

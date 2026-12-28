# rust-harness-gates

The gates every repository of the Rust harness shares: rules and words as data, and one small
program that reads them. A repository takes the program from the flake of this one and contains no
copy of a gate.

## The data

| File | What it states |
|---|---|
| `rules/*.yml` | The rules of the syntax of Rust, Nix, shell and Python, as [ast-grep](https://ast-grep.github.io) reads them. The name of the file is the gate. |
| `words.toml` | The words no text and no name may contain, by the kind of the name and the position of the word. |
| `layers.toml` | The layers, from the innermost to the outermost. |
| `hooks.toml` | The commands an agent never runs, and the rules it is reminded of. |
| `commands.toml` | The foreign programs that judge the tree: `nixfmt`, `statix`, `deadnix`, `shellcheck`, `rustfmt` and `mdbook`. |

A rule applies to production code. `metadata.tests: true` applies it to tests too, and
`metadata.unit: true` exempts the crates that `.config/nextest.toml` excludes as end-to-end tests.
`metadata.text` is a pattern a source has to contain before the rule looks at it. It spares a rule
that searches the whole source the sources it cannot match, and never changes a finding.

## The gates in `src`

What compares several files is no pattern, so it is code: the vocabulary and its unused terms,
verbs, the layers, the adapters, the graph of the crates, the files a source embeds, siblings,
double exports, the books, the pipeline, the outputs of the flake, the coverage and the message of a
commit.

## The program

```
gates check              judge the tree in the current directory
gates book               print the book of terms of every crate and every project of Java
gates coverage <crate>   run the tests of a crate and judge the regions they reach,
                         with every further argument passed to cargo
gates coverage <crate> --program <path>
                         judge as well what the tests reach in a program they start,
                         built ahead with the same instrumentation
gates coverage <crate> --test-crate <crate>
                         run the tests of another crate as well, such as the crate
                         whose tests start the program of this one
gates commit <file>      judge the message of a commit
gates hook               judge the call of a tool an agent is about to make, whose payload
                         comes from the standard input
gates test <program>     run every test of a program of tests in a process of its own, one
                         after the other and each within five minutes, with every further
                         argument passed to the program
```

## Usage in a repository

The flake of a repository names this one as an input:

```nix
rust-harness-gates = {
  url = "github:clemenscodes/rust-harness-gates";
  inputs = {
    crane.follows = "crane";
    nixpkgs.follows = "nixpkgs";
    rust-overlay.follows = "rust-overlay";
  };
};
```

`packages.x86_64-linux.gates` is the program. The dev shell, the checks of the flake and the hook
`commit-msg` take it from there, so a repository contains no crate, no member and no directory for
the gates. `flake.lock` pins the commit, and `nix flake update rust-harness-gates` moves it. Every
member of the workspace is a crate under `crates`, and the gate `dependencies` refuses any other.

### The vocabulary of a crate

`crates/<path>/vocabulary.toml` defines the terms of the crate, one line each:

```toml
"Domain Event" = "What happened in the domain, as a value."
```

`gates book` prints `docs/UBIQUITOUS_LANGUAGE.md` from it, and `gates check` refuses a book it did
not print. A crate also speaks the terms of every crate it depends on, whether that crate is in the
repository or linked from git: a linked crate brings its `vocabulary.toml` with it.

### A project of Java

A directory outside `crates` that contains a `vocabulary.toml` and, anywhere below it, a source
`*.java` is a project of Java. Its `vocabulary.toml` has the format of a crate's, and `gates book`
prints its `docs/UBIQUITOUS_LANGUAGE.md` beside it. A source of Java belongs to the innermost project
above it. A source below `src/test` is test code, and no gate judges the names of test code of Java.
A source of Java outside every project is judged only by `word`.

The gate `language` judges every identifier a source of Java declares or uses, under the rule of a
crate: the declaration of a class, an interface, an enum, a record, a method, a field, a variable,
a parameter, an enum constant and a type parameter passes only on terms, and every other identifier,
the segments of the `package` and of every `import` included, may also be a name of a library the
project speaks. The name of a method behind `@Override` and the name of a constructor are uses, since
another type dictates them. `var` is no identifier.

A project speaks its own terms, the names `[languages]` of `gates.toml` lists under `java`, the
standard library, and those of every library an `import` of the project names. The library of an import
is the value of the longest key of `[libraries]` that is a package above the import, so with
`ghidra = "ghidra"` the import `ghidra.program.model.listing.Function` belongs to `ghidra`, and an
import no key reaches brings no library.

`unused-term`, `participle`, `ubiquitous-language` and the rules of `word` for names judge a project
of Java as they judge a crate. The gates of the syntax of Rust, `verb` and the gates of the graph do
not apply to it.

### The setting of a repository

`gates.toml` at the root contains the names this repository uses and what its owner admits:

```toml
nouns = ["posting"]
texts = ["foo"]

[admissions]
unsafe-code = ["crates/platform/wrapper"]

[foreign_names]
"packages/git/configuration" = ["keepBackup"]

[languages]
rust = ["Vec", "push"]
std = ["TcpListener", "bind"]
wgpu = ["Device", "create_buffer"]

[libraries]
"com.google.gson" = "gson"
```

This repository contains no names of any project, of a foreign crate or of a standard library. Each
project lists the names it uses in `[languages]` of its own `gates.toml`: `rust` and `std` for the
language and its standard library, which every crate speaks, and one key for every dependency as
`Cargo.toml` writes it, which counts for every crate that depends on it directly.

`nouns` ends the complaint about a noun in `-ing` or `-ed`, `texts` refuses more
words in every text, `admissions` names the paths a gate does not judge, `foreign_names` lists for
one file the exact names another program reads, although they contain a refused word, and `libraries`
names the library of a package of Java. `gates coverage` reads `admissions` as well: `coverage` lists
the code no test can reach, such as the code that opens a real device.

A file under `tests/<suite>` of a crate is admitted where a profile of `.config/nextest.toml` selects
the suite by `binary(~<suite>)`. A crate that leaves a task of the flake out through
`workspace.inheritedTasks.exclude` of its `moon.yml` has no check of that task in the flake.

## Changing a gate

`tests/<case>/tree` contains code that breaks the rules and `tests/<case>/expectation.txt` every
finding. Break the rule there first, then change the rule, then compare the findings:

```sh
cargo nextest run
```

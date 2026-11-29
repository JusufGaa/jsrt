[English](README.md) | [简体中文](README_zh.md)

# gada examples

Runnable examples for the [`gada`](https://github.com/hanuman-rs/jsrt) JavaScript runtime abstraction.

## Run

From the repository root:

```sh
cargo run -p examples --example hello
cargo run -p examples --example eval
cargo run -p examples --example cycle
cargo run -p examples --example stage1
cargo run -p examples --example stage3
```

| Example | Description |
| --- | --- |
| `hello` | Evaluate a string and print the result |
| `eval` | Eval, snapshot (`save` / `restore`) round-trip |
| `cycle` | Object graphs with self-cycles and cross references across snapshots |
| `stage1` | Dump scopes and comment-stripped code chunks from the preprocessor |
| `stage3` | Run a full stage1 -> stage2 -> stage3 pipeline on a worker |

## Backend

By default the examples use the V8 backend. To switch to QuickJS, add
`--no-default-features --features quickjs`:

```sh
cargo run -p examples --example hello --no-default-features --features quickjs
```

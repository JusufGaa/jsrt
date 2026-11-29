[English](README.md) | [简体中文](README_zh.md)

# gada 示例

[`gada`](https://github.com/hanuman-rs/jsrt) JavaScript 运行时抽象的可运行示例。

## 运行

在仓库根目录执行：

```sh
cargo run -p examples --example hello
cargo run -p examples --example eval
cargo run -p examples --example cycle
cargo run -p examples --example stage1
cargo run -p examples --example stage3
```

| 示例 | 说明 |
| --- | --- |
| `hello` | 求值一个字符串并打印结果 |
| `eval` | 求值与快照（`save` / `restore`）往返 |
| `cycle` | 跨快照保留自引用与交叉引用的对象图 |
| `stage1` | 输出预处理器的作用域与去注释代码块 |
| `stage3` | 在 worker 上跑完整的 stage1 -> stage2 -> stage3 流水线 |

## 后端

默认使用 V8 后端。切换到 QuickJS 时加上
`--no-default-features --features quickjs`：

```sh
cargo run -p examples --example hello --no-default-features --features quickjs
```

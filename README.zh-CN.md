<p align="center">
  <img src="docs/super-surfer/logo.png" width="152" alt="Super-Surfer 标志">
</p>

<h1 align="center">Super-Surfer</h1>

<p align="center">
  面向 macOS 的 Verdi 波形查看替代方案。启动快，可追踪 RTL 信号，也能从波形直接跳到源码。
</p>

<p align="center"><a href="README.md">English</a></p>

![在 macOS 上追踪信号，Driver 和两个 Load 出现在原信号下方。](docs/super-surfer/trace.png)

## 下载

[最新 Release](https://github.com/sujianleo/Super-Surfer/releases/latest) 提供适用于 macOS 14 或更新版本的 Apple Silicon 原生应用。下载解压后打开 `Super-Surfer.app`。

## 环境要求

| 要做什么 | 需要什么 |
| --- | --- |
| 查看 VCD、FST 或 GHW 波形 | macOS 和 Super-Surfer 可执行文件 |
| 从源码构建 | Rust 1.92 或更新版本、Xcode Command Line Tools |
| 运行自带的 Trace 例子 | Python 3.8 或更新版本，且 `slang-server` 在 `PATH` 中 |
| 从波形跳到 RTL | 将 VS Code 安装在「应用程序」中，或把 `code` 命令加入 `PATH` |

## 快速试用

在仓库根目录构建并打开示例波形。

```sh
git submodule update --init --recursive
cargo build --locked --release -p surfer
./target/release/surfer examples/super-surfer/pulse_timer.fst
```

要试 **信号追踪和源码跳转**，通过 slang-server 打开同一个例子。可以直接在 VS Code 集成终端运行。

```sh
python3 examples/super-surfer/open-trace.py ./target/release/surfer
```

使用下载的应用时，将命令里的可执行文件路径换成 `/path/to/Super-Surfer.app/Contents/MacOS/surfer`。

1. 展开 `tb_pulse_timer` → `dut`，在 **Variables** 点击 `expires`，把它加入波形。
2. 选中 `expires` 波形行，按 **⌘⇧D** 加入 Driver `remaining`，再按 **⌘⇧L** 加入 Loads `done` 和 `timeout_seen`。结果放在原信号正下方的可折叠分组 `expires trace` 里。
3. 右键分组里的 `remaining`，选 **Go to declaration**。VS Code 会打开 `pulse_timer.sv` 并定位到该信号的声明。原信号 `expires` 也能用同一入口跳转。

![从波形中的 Trace 结果跳到 VS Code 里的 RTL 声明。](docs/super-surfer/source-jump.png)

试用时保持终端命令运行。换成自己的工程时，RTL filelist 要与波形的层级一致。每次 Trace 追踪一层，只会加入波形文件里已有的信号。 [安装 slang-server](https://hudson-trading.github.io/slang-server/start/installing/) · [WCP 配置](https://hudson-trading.github.io/slang-server/start/config/#wcpcommand)

## 波形操作

| 入口 | 用法 |
| --- | --- |
| **Variables** → 漏斗 | 组合筛选名称和信号类型。用例子试试勾选 **Output** 并输入 `*e*`。 |
| **C** / **T** | `C` 打开 16 色、4 档线宽面板，`T` 直接轮换颜色。 |
| **⌘D** / **⌘Z** | 清空已显示信号，再用一次撤销恢复。标记和分隔线会保留。 |

端口方向筛选依赖波形元数据。示例 FST 带有端口方向，普通 VCD 通常不包含该信息。

<details>
<summary>查看筛选、配色和清空撤销的实拍</summary>

![用信号类型和通配符筛选。](docs/super-surfer/filter.png)

![紧凑色块面板和线宽选项。](docs/super-surfer/palette.png)

![清空波形列表和撤销后的对比。](docs/super-surfer/clear-undo.png)

</details>

## 上游与许可证

Super-Surfer 基于 [Surfer v0.7.0](https://gitlab.com/surfer-project/surfer/-/tree/v0.7.0)，沿用 [EUPL-1.2](LICENSE-EUPL-1.2.txt)。macOS 快捷键、Trace 分组、配色面板和信号筛选由 Su苏健 于 2026-12-08 修改。

[Surfer 文档](https://docs.surfer-project.org/book/) · [示例 RTL](examples/super-surfer/pulse_timer.sv) · [测试平台](examples/super-surfer/tb_pulse_timer.sv)

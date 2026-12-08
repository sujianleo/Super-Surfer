<p align="center">
  <img src="docs/super-surfer/logo.png" width="152" alt="Super-Surfer logo">
</p>

<h1 align="center">Super-Surfer</h1>

<p align="center">
  A fast macOS alternative to Verdi's waveform viewer. Trace RTL signals and jump straight to their source.
</p>

<p align="center"><a href="README.zh-CN.md">简体中文</a></p>

![Super-Surfer on macOS with a driver and two loads grouped below the selected signal.](docs/super-surfer/trace.png)

## Download

The [latest release](https://github.com/sujianleo/Super-Surfer/releases/latest) includes a native app for Apple Silicon Macs running macOS 14 or newer. Unzip the download and open `Super-Surfer.app`.

## Requirements

| What you want to do | What you need |
| --- | --- |
| View VCD, FST, or GHW waveforms | macOS and the Super-Surfer executable |
| Build from source | Rust 1.92+ and Xcode Command Line Tools |
| Run the bundled Trace demo | Python 3.8+ and `slang-server` on `PATH` |
| Jump from a waveform to RTL | VS Code installed in Applications or its `code` command on `PATH` |

## Quick start

Build from the repository root and open the bundled waveform.

```sh
git submodule update --init --recursive
cargo build --locked --release -p surfer
./target/release/surfer examples/super-surfer/pulse_timer.fst
```

To try **signal tracing and source navigation**, launch the same waveform through slang-server. You can run this in the VS Code terminal.

```sh
python3 examples/super-surfer/open-trace.py ./target/release/surfer
```

For the downloaded app, pass `/path/to/Super-Surfer.app/Contents/MacOS/surfer` as the executable instead.

1. Expand `tb_pulse_timer` → `dut` and click `expires` in **Variables** to add it to the waveform.
2. Select the `expires` row. Press **⌘⇧D** to add its driver `remaining`, then **⌘⇧L** to add its loads `done` and `timeout_seen`. The results appear in the collapsible `expires trace` group directly below the signal.
3. Right-click `remaining` in that group and choose **Go to declaration**. VS Code opens `pulse_timer.sv` at the signal declaration. The same action works from the original `expires` row.

![From the traced signal in Surfer to its RTL declaration in VS Code.](docs/super-surfer/source-jump.png)

The demo keeps its WCP session open while the terminal command runs. For your own project, use an RTL filelist that matches the dumped hierarchy. Each trace follows one connection hop and adds signals present in the dump. [slang-server installation](https://hudson-trading.github.io/slang-server/start/installing/) · [WCP configuration](https://hudson-trading.github.io/slang-server/start/config/#wcpcommand)

## Waveform controls

| Control | What it does |
| --- | --- |
| **Variables** → funnel | Combine name patterns and signal types. Try **Output** and `*e*` in the demo. |
| **C** / **T** | Open the palette with 16 colors and four line widths, or cycle the signal color directly. |
| **⌘D** / **⌘Z** | Clear displayed signals, then restore the view in one undo. Markers and dividers are kept. |

Port-direction filters use the waveform's metadata. The demo FST includes port directions. Ordinary VCD dumps generally omit them.

<details>
<summary>See the filter, palette, and clear/undo screenshots</summary>

![Signal filtering by type and wildcard.](docs/super-surfer/filter.png)

![The compact palette with per-signal color and line width.](docs/super-surfer/palette.png)

![The waveform view after clearing and after undoing.](docs/super-surfer/clear-undo.png)

</details>

## Upstream and license

Super-Surfer is an independent fork of [Surfer v0.7.0](https://gitlab.com/surfer-project/surfer/-/tree/v0.7.0), licensed under the [EUPL-1.2](LICENSE-EUPL-1.2.txt). macOS shortcuts, Trace grouping, the palette, and variable filters were modified by Su苏健 on 2026-12-08.

[Surfer documentation](https://docs.surfer-project.org/book/) · [Example RTL](examples/super-surfer/pulse_timer.sv) · [Testbench](examples/super-surfer/tb_pulse_timer.sv)

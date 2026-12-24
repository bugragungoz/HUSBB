> [!WARNING]
> **v0.4.0 尚未在真实示波器上测试。** 上一个版本 [v0.3.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.3.0) 我在自己的 DSO2D15 上简单试用过。新版本目前只通过了自动测试，并在演示模式下运行过，因此重要的数值请与示波器自身的屏幕核对。如果出现问题，请退回 v0.3.0 并提交 issue。

<p align="center">
  <img src="assets/icon.svg" width="96" alt="HUSBB 标志：深色示波器屏幕上的绿色正弦波">
</p>

<h1 align="center">HUSBB</h1>
<p align="center"><b>Hantek DSO2D15 USB Bridge</b> - 在电脑上使用 DSO2D15：双通道实时显示，借助笔记本电脑的算力进行分析。</p>

<p align="center">
  <a href="README.md">English</a> |
  <a href="README.tr.md">Türkçe</a> |
  <b>简体中文</b> |
  <a href="README.ja.md">日本語</a> |
  <a href="README.de.md">Deutsch</a> |
  <a href="README.es.md">Español</a> |
  <a href="README.ru.md">Русский</a>
</p>

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases"><b>下载</b></a> · <a href="docs/MANUAL.md">用户手册（英文）</a> · <a href="docs/FEATURES.md">全部功能（英文）</a> · <a href="CHANGELOG.md">更新记录（英文）</a></p>

![HUSBB：CH1 和 CH2、时间光标、带统计的测量表（演示模式）](docs/screenshot-scope.png)

HUSBB 是一款用于 **Hantek（汉泰）DSO2D15** 示波器的 Windows 应用。它通过 USB 实时显示两个通道，在电脑上进行分析，并生成可用于报告的图，无需 Hantek 的软件。仅为 DSO2D15 编写。

## 功能

- **实时屏幕：** 两个通道来自同一次采集，每秒约 1.5 条记录（示波器的 USB 上限）；通道、时基和触发可在电脑上设置。
- **报告用图：** 文字、箭头、光标、局部放大、拟合曲线和理论曲线；可存为 PNG、SVG 和 PDF。
- **测量：** 每个通道 40 项，带统计、趋势、限值和通过/失败模板。
- **频谱与谐波：** FFT、THD，以及像电能分析仪那样的谐波柱状图。
- **记录：** 数小时的记录存于一个文件，无需示波器即可再次打开；支持 CSV 导入和导出。
- **波特图：** 用内置信号发生器扫频得到的增益和相位。
- **信号发生器：** 全部波形，以及自定义波形编辑器。
- **解码：** UART、I2C、SPI、CAN、LIN 和 1-Wire。

| 图编辑器 | 谐波 |
|---|---|
| ![图编辑器](docs/screenshot-figure.png) | ![谐波](docs/figure-harmonics.png) |

## 安装

1. 从 [Releases](https://github.com/bugragungoz/HUSBB/releases) 下载**其中一个**：`HUSBB-0.4.0-x64.msi`（安装包）或 `HUSBB-0.4.0.exe`（便携版，无需安装）。
2. 如果没有 VISA，请安装：Keysight IO Libraries 或 R&S VISA。缺少时 HUSBB 会显示链接。
3. 将示波器**背面**的 USB 口连接到 64 位 Windows 10 或 11 电脑，然后启动 HUSBB。
4. HUSBB 没有代码签名。如果 SmartScreen 弹出提示：**更多信息** > **仍要运行**。

如果连接反复断开，请在中间接一个普通的 USB 2.0 集线器；在我的笔记本电脑上这解决了问题。详见[手册](docs/MANUAL.md#15-troubleshooting)。

## 开发

需要 [Rust](https://rustup.rs)（stable）：

```bash
cargo run --release -- --demo   # 模拟示波器，无需硬件
cargo test                      # 测试
```

安装包、命令行选项和代码结构：[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。USB 协议：[docs/PROTOCOL.md](docs/PROTOCOL.md)。脚本控制：[docs/REMOTE.md](docs/REMOTE.md)。（均为英文）

## 如何做出来的

使用 Claude Opus 5.5 和 5.6 开发。协议通过分析示波器的固件更新文件和 Hantek 的 PC 软件得到；没有改动示波器的固件。感谢 [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) 和 [EEVblog](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/) 讨论帖的前期工作（[全部致谢](docs/DEVELOPMENT.md#credits)）。与 Hantek 无关。

## 许可证

[MIT](LICENSE)

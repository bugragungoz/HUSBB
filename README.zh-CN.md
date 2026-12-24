> [!NOTE]
> **尚未在示波器上测试：** [0.4.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.4.0) 是预发布版本。它已通过自动测试，并可在演示模式下运行，但尚未在真实的 DSO2D15 上试用。下方的下载链接为 0.3.0。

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

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases/latest"><b>下载 HUSBB</b></a> · <a href="docs/MANUAL.md">用户手册（英文）</a></p>

![HUSBB：CH1 和 CH2、时间光标、带统计的测量表（演示模式）](docs/screenshot-scope.png)

HUSBB 是一款面向 **Hantek（汉泰）DSO2D15** 示波器的原生 Windows 应用（Rust，基于 wgpu 的 egui）。它通过 USB 从同一次采集中读取两个通道，按示波器自身的方式绘制波形，并完成示波器本身做不到的事情：频谱与谐波分析、数学通道、测量统计与趋势、可回看的记录历史、连续记录，以及带拟合曲线、可直接用于报告的图表 - 无需 Hantek 的 PC 软件。本软件专为 DSO2D15 编写，也只在 DSO2D15 上测试过。

<p align="center">
  <img src="docs/figure-fit.png" width="49%" alt="用 HUSBB 制作的图：RC 低通的放电过程，叠加拟合的指数曲线，时间常数列在表中">
  <img src="docs/figure-harmonics.png" width="49%" alt="用 HUSBB 制作的图：方波在 RC 低通前后的各次谐波柱状图，并标出理论值">
</p>

## 为什么要做它

在 **3.0.1（2025-04-18）** 固件上，Hantek 为 DSO2D15 提供的 PC 软件什么也显示不出来：它发送 `PRIVate:WAVeform:DATA:ALL?`，而该固件已不再响应这条命令。文档中的 `:WAVeform:DATA:ALL?` 虽然有响应，但两个通道都打开时，它会把同一个通道的数据发送两次。

通过对 DSO2D15 固件进行逆向工程，找到了 `:WAVeform:DATA:DISP?`：它返回所有已打开的通道，每个通道都来自同一次采集中各自的缓冲区 - 正是示波器当前正在绘制的那条记录。HUSBB 使用的就是这条命令，因此无需来回切换通道、不丢失采样点（每个通道屏幕上的全部 3850 个点），CH1 与 CH2 之间的时间关系也是真实的。两个通道的数据一旦到达电脑，其余的一切都在电脑上计算。详情见 [docs/PROTOCOL.md](docs/PROTOCOL.md)（英文）。

## 功能

**示波器**
- 双通道实时显示，使用示波器自身的颜色（CH1 黄色，CH2 绿色），每秒约 1.5 条新记录 - 这是 DSO2D15 在 USB 上的自身上限。
- **Live link 开关。** 关闭时 HUSBB 不发送任何命令，约 5 秒后 DSO2D15 解锁按键；打开后 HUSBB 重新接管。
- 示波器通过 USB 提供的全部设置，每次修改后都会回读：运行 / 停止、单次、自动设置；通道开关、V/div、垂直位置、**耦合（DC/AC/GND）、探头（1x-1000x）、20 MHz 带宽限制、反相**；时基、**水平位置、YT / XY / 滚动**；示波器自身的**采集方式（普通、平均、峰值检测、高分辨率）和存储深度**。
- **八种触发类型：** 边沿、脉宽、斜率、超时、窗口、间隔、欠幅（runt）和视频，并支持释抑、噪声抑制和强制触发；可根据信号计算 50% 电平。
- **像在示波器上一样直接操作：** 拖动通道标记移动波形，拖动 **T** 标记设置触发电平，拖动 **▼**
  设置触发位置——波形跟随指针，松开后设置发送到示波器；双击居中。**右键菜单**可为指针下的波形
  添加测量，并打开光标、保持、复制和导出。
- **示波器自身的屏幕**截图（`:DISPlay:DATA?`）。

**信号发生器（DSO2D15 中的 "D"）**
- 输出开关；正弦、方波、锯齿、指数、噪声、直流和四个任意波形槽位；频率、幅度、偏置和占空比；**AM / FM 调制**和**脉冲串（Burst）**。
- **波形编辑器：** 预设形状（sinc、高斯、阻尼正弦、心电、阶梯……）、**公式**（`sin(2*pi*3*x) * exp(-2*x)`）、**手绘**、从 CSV / TXT / WAV / `.arb` 文件或已采集的波形导入，导出为 `.arb`（示波器自身格式）或 CSV，并**下载到 ARB1-ARB4** - 与 Hantek WaveEditor 相同的协议，从该软件和固件中分析得到。

**在电脑上分析**
- CH1、CH2 和数学通道的**频谱（FFT）**：矩形、Hann、Hamming、Blackman-Harris 和平顶窗，dBV 刻度，线性或对数频率轴，平均或峰值保持，峰值列表，**THD、THD+N、SFDR、SNR、SINAD 和 ENOB**，以 dBc 表示的谐波电平，以及**频谱瀑布图**。自动显示并跟随**信号的前十次谐波**，并在峰值列表中标出次数；双击显示整个频段。
- **像电能质量分析仪那样用柱状图显示谐波**：信号中各次谐波各占多少，最高到第 10、25 或 50 次，可用百分比、有效值或 dB 表示，CH1、CH2 和数学通道并排显示，并给出 **THD**。按整数个周期计算，因此方波在任何时基下都是 33.3 %、20.0 %、14.3 %。点击某次谐波，即可在波形上叠加到该次为止所有谐波之和。
- 使用内置信号发生器的**频率响应（伯德图）**：对数正弦扫频，每个频率自动设置时基和 V/div，由两个通道计算增益和相位，在图上标出 **-3 dB 带宽、相位裕度和增益裕度**，可导出为 PNG、SVG、PDF 或 CSV。
- **模板测试（通过/失败）**：在波形周围生成容差带，逐条检查新记录，标出超出容差带的采样点，统计通过/失败次数，失败时可停止并保持，模板可保存和加载为 CSV。
- **测量限值**：可为测量表中的任意测量设置下限和上限；数值以绿色或红色显示，按测量和按记录统计失败次数。记录失败时可蜂鸣（Windows）、停止示波器并保持该记录、保存为 CSV 和 PNG，并写入失败日志，适合无人值守的长时间测试。PDF 报告中会显示 PASS / FAIL。
- **数学通道：** CH1 + CH2、CH1 - CH2、CH2 - CH1、CH1 × CH2、CH1 / CH2、反相、绝对值、微分、积分、零相位低通滤波、交流分量；以及由 CH1、CH2 和时间组成、带自定单位的**公式**（W 的 `ch1 * ch2`，分流电阻电流用 A 的 `ch2 / 0.1`，dB 的 `20 * log10(abs(ch2 / ch1))`；三角、指数、取整和 min/max 函数）。
- **串行协议解码：UART**（自动识别波特率）、**I2C**、**SPI**、**CAN**（标准帧和扩展帧、去除填充位、校验 CRC 和 ACK、自动识别位速率）、**LIN**（由同步字节测量位速率、标识符奇偶校验、经典和增强校验和）和 **1-Wire**（复位与在线脉冲、带 CRC 校验的 ROM 命令和 ROM 码、搜索、高速模式；DS18B20 温度传感器的暂存器直接显示为 °C），显示在波形下方并以列表列出，列表可保存为 CSV。悬停在列表项上会在屏幕上标出该项；单击则保持该记录并放大显示该项。
- 带 CH1 → CH2 相位的 **XY 模式**；**平均**（2-256 条记录）和**包络**、**余辉**、**电压直方图**、**sin(x)/x**、两条**参考波形**。
- 用滚轮和鼠标**缩放和平移**；顶部的**全记录条**显示整条记录以及屏幕上是哪一部分，拖动其中的框即可沿记录移动。

**测量**
- 每条波形 40 项（含 **THD**） - 频率、周期、±占空比、±脉宽、上升和下降时间、峰峰值、最大值、最小值、顶值、底值、中间值、幅度、平均值、RMS、交流 RMS、周期平均和周期 RMS、过冲、预冲、以 dBV / dBu 表示的 RMS、50 Ω 下的 dBm 功率 - 以及 CH1 → CH2 的**延迟和相位**。
- 新增：**±压摆率**、上（90 %）和下（10 %）电平、**面积和周期面积**、**波峰因数**、**最大值和最小值出现时刻**、**突发宽度**、**±脉冲数和边沿数**。
- 带**统计**的测量表（当前值、平均、最小、最大、σ、次数），每行附迷你趋势线；任意测量的**趋势**图；吸附到真实采样点的**时间和电压光标**；标记。可将测量表（或单独一行）**复制**到电子表格，带格式或为带单位的纯数字；右键单击某行可查看趋势、设置限值或删除。拖动行可调整顺序，按 Delete 删除选中的行。每项测量都有一句话的定义：在 Measure 标签页中将指针移到其名称上即可看到。
- **测量记录的一部分**：整条记录、屏幕上显示的部分（缩放）或两条时间光标之间，范围外的部分会变暗。**按周期统计**时，周期、频率、脉宽、占空比、上升和下降时间会把记录中的每个周期分别计入，因此最小、最大和 σ 能反映周期间的抖动。两者都可在测量表上方的按钮中切换。
- **查看数值从何而来**：将指针悬停在测量表中的某项测量上（或在添加前悬停在屏幕菜单中的测量上），屏幕会标出测量所用的电平、边沿和区间（上升时间的 10 % 与 90 % 电平及边沿、一个周期、通道间延迟），并用一行文字说明测量方法。单击该行可保留标记，按 Esc 清除。
- **波形命名**（Vin、Vout 等）：显示在屏幕上的标记旁、测量表、图表和报告中；文件和命令仍使用 CH1、CH2 和 MATH。

**图表** - 在电脑上细看记录的工作区
- 一、二或四个图表并排：**波形、频谱、XY、直方图、测量趋势和测量值分布**，每个图表有自己的信号源和设置。
- **工具：** 滚轮缩放（x；Shift：y；Ctrl：两者）、**框选缩放**、平移、撤销缩放、适应数据；线性或**对数坐标轴**；时间轴或频率轴可在图表间**联动**。
- **标记 A 和 B** 及其间的实时表格：A、B 处的值，B - A，最小、最大、平均、RMS、峰峰值、σ、Δt 和 1/Δt；固定在图上的**注释**；每条曲线的指针读数。
- **快照：** 保留屏幕上的曲线，与之后的记录（虚线）对比，或将 CSV 导入为曲线。
- 将选中的图表或全部图表合成一张图**导出**：**PNG**（最高 4K）、**SVG**（矢量）、**PDF** 或 **CSV**，深色或浅色（用于打印），带标题、日期和统计表——与屏幕一致，包括标记、注释和缩放。可**复制为图片**到剪贴板。

**用于报告的图表** - Figure 视图把一条记录变成可放进报告的图
- **Send to figure**（屏幕菜单、Export 菜单）获取屏幕上显示的内容：波形、参考波形、缩放、光标、
  标记、带截至当前的均值/最小值/最大值的测量结果以及示波器设置。频谱、**李萨如图形（XY）**、
  伯德图以及 Graphs 视图中的任一图表也可以发送过去。CSV 和 TXT 文件（导出文件、记录、测量日志、
  其他程序的数据）以及保存的图表（`.husbbfig`）也可以同样打开。
- **标注**：文字、箭头、直线、矩形、椭圆和高亮区间，固定在波形上，缩放时随之移动；带读数的
  **时间和电平光标**；跟随波形并显示其数值的**跟踪点**。
- 默认使用主题的颜色，每种颜色、线宽、线型（实线、虚线、点线、点划线）和**数据点标记**（圆、方、
  三角等）都可修改；每条波形各自的伏/格和位置；曲线可按采样点、**sin(x)/x** 或**平滑**绘制。
  导出为 **PNG（1x、2x、4x）、SVG 或 PDF**，或复制图像。
- **曲线拟合**：从测量中求出时间常数、正弦、阻尼振荡（频率、ζ、Q）、截止频率、二阶滤波器、斜率或
  电阻，每个值都带标准误差，曲线带 R²；也可把**理论曲线**叠加在测量上，包括自己的公式
  （`R = 1.6k; C = 100n; 3.3*(1 - exp(-t/(R*C)))`）。对于谐波，短横线标出每根柱子应有的高度。
- **给完成的图换上新数据**（U）：标题、注释、光标、名称、颜色和尺寸保持不变，测量值和拟合曲线随新
  记录更新。
- **按论文规范排版**：单位只在坐标轴标题中写一次（*Time (ms)*），也可像示波器那样写在每个数字旁；
  支持**上下标**（V_out、10^-6）和符号面板（Ω、µ、τ、φ、± 等）。
- **一键黑白**（B）：白纸黑墨，各条波形以线型和标记区分，适合期刊、学位论文和黑白打印机；PNG 为
  灰度图，PDF 不含颜色。
- **适合打印**：页面以**厘米**为单位（通栏、中等、论文单栏或任意宽度），标签以**磅**为单位；
  PNG、SVG 和 PDF 文件都带有该宽度。**矢量** PDF、与 Times New Roman 同宽的**衬线字体**，还可把
  **LTspice** 仿真叠加在测量波形上。
- **每张导出的图像都带签名**：顶部是标题栏（*HUSBB HantekUSBBridge*），底部是签名栏（左侧
  *bugra*，右侧 *github.com/bugragungoz*），风格随主题变化；两者都可在设置中关闭。

![Figure 视图：发送到图表的一条记录，带注释、箭头、光标和跟踪点，可直接导出（演示模式）](docs/screenshot-figure.png)

**记录与导出**
- **符合电子表格习惯的 CSV**：HUSBB 写出的每个 CSV 都可选择分隔符（逗号、分号或制表符）、
  小数点或小数逗号、科学计数或普通数字、时间单位（s、ms 或 µs），并可在顶部用 `#` 行写入示波器
  设置。波形记录和测量日志可在达到指定记录数或时间后自动停止；测量日志可作为数值随时间变化的图
  打开。
- 最近 100-5000 条记录的**历史**：冻结画面后用方向键往回翻。
- 将**每一条记录**保存为 CSV，或为长时间测试**记录测量日志**。
- 一键**导出**（PNG、CSV、WAV、频谱 CSV），另存为 **TXT（Excel）、JSON、NumPy**、单页 **PDF 报告**，或**复制屏幕**（也可反色以便打印）。
- **设置文件**：分析设置以及示波器的通道、时基、触发、采集和信号发生器设置保存在一个文本文件中（载入的设置绝不会打开信号发生器输出）。
- **会话**：将整个历史（每条记录及其设置）保存为一个压缩的 `.husbb` 文件，之后可在任何电脑上、无需示波器打开，逐条浏览、测量、解码和导出；测量统计和趋势覆盖整个会话。将 `.husbb` 或 `.ron` 文件拖放到窗口即可打开；**最近打开**（导出菜单、Ctrl+K）列出最近的会话和设置文件。
- **远程控制**（在设置中开启前保持关闭）：同一台电脑上的脚本（Python、MATLAB、LabVIEW）可通过 TCP 发送 SCPI 风格的命令，读取测量值和波形、修改示波器和信号发生器设置并保存文件，同时 HUSBB 继续显示示波器画面。只有本机程序可以连接；参见 [docs/REMOTE.md](docs/REMOTE.md) 和 [examples/remote.py](examples/remote.py)。

**安全设计** - HUSBB 只发送固定列表中的命令；固件中的出厂、EEPROM 和校准命令在代码中被拒绝。**演示模式**可模拟一台 DSO2D15（包括信号发生器）。

可在设置中切换的 **七种主题**：**Bugra**（默认）- 暖黑底色、唯一的绿色强调色、圆角控件；
**Bugra light** - 暖白纸色，白色屏幕便于打印；**Lab** - 深蓝背景上的石板色面板与通道卡片；
**Hantek** - 逐色还原 DSO2D15 自身的屏幕，包括网格、方框和标签；**Graphite** - 中性灰与蓝色；
**Midnight** - 深海军蓝与青绿色；**Paper** - 适合打印的冷白色。图表和导出的图像跟随主题，或使用
为其单独选择的主题。

**快速操作** - **Ctrl+K** 只需输入几个字母即可找到任意命令（"meas rise ch2"、"export"、"xy"），按 Enter 执行；
**界面大小**可在设置中或用 Ctrl + / Ctrl - 在 90% 到 150% 之间调整，在小尺寸笔记本屏幕上工具栏会收成图标。
在示波器连接之前，屏幕会显示连接进行到哪一步（VISA 驱动、USB、会话）以及每一步可以尝试的方法；首次启动时，一张简短的卡片会介绍在屏幕上可以用鼠标做什么。
**Ctrl+Z** 可撤销在屏幕上拖动修改的设置、自动设置以及删除的测量或标记；屏幕底部的确认提示中也有 **Undo**（撤销）按钮。

![数值从何而来：在表中选中 CH1 的上升时间，屏幕上标出 10 % 和 90 % 电平以及测量所用的边沿（演示模式）](docs/screenshot-marks.png)

![图表：带标记 A、B 和注释的波形、频谱、直方图和频率趋势，各带一个快照及其统计（演示模式）](docs/screenshot-graphs.png)

![时域与频谱：峰值、THD、数学通道和 FFT 设置（演示模式）](docs/screenshot-fft.png)

![谐波柱状图：方波（CH2）及其经过 RC 低通后的波形（CH1），两条波形上都叠加了前五次谐波之和（演示模式）](docs/screenshot-harmonics.png)

![包络、余辉、直方图和测量趋势（演示模式）](docs/screenshot-analysis.png)

![信号发生器：载入 ARB2 的任意波形显示在 CH1 上，并附频谱和瀑布图（演示模式）](docs/screenshot-generator.png)

![谐振低通滤波器的频率响应：增益和相位、-3 dB 带宽和相位裕度，使用内置信号发生器扫频（演示模式）](docs/screenshot-bode.png)

## 下载

从 [Releases](https://github.com/bugragungoz/HUSBB/releases/latest) 下载：
- **`HUSBB-<版本>-x64.msi`** - 安装包：HUSBB 安装到 *Program Files*，并在开始菜单和桌面创建快捷方式；可在 *设置 -> 应用* 中卸载。更新时保留设置。
- **`HUSBB-<版本>.exe`** - 同一程序的便携版，单个文件，无需安装。

各版本的变更：[CHANGELOG.md](CHANGELOG.md)（英文）。

Windows 与示波器通信唯一需要的是 VISA - 与 Hantek 自己的软件完全一样；Hantek 的光盘中甚至附带了 Keysight IO Libraries 安装程序（`Driver/IOLibSuite_*.exe`）。缺少时 HUSBB 会给出下载链接。HUSBB 没有代码签名，Windows SmartScreen 可能会提示一次：点击 *更多信息* -> *仍要运行*。

## 运行要求

- Windows 10 或 11（64 位），以及一台 Hantek DSO2D15（已在固件 3.0.1(250418.00) 上测试）。
- 支持 USBTMC 的 VISA，使示波器出现在设备管理器的 *USB Test and Measurement Devices* 下：Keysight IO Libraries 或 R&S VISA（已用 R&S VISA 7.2 和 IVI `ausbtmc` 驱动测试）。HUSBB 在运行时加载 `visa64.dll`。
- 使用示波器**背面**的 USB-B 接口。
- 图形使用 Direct3D 12，失败时使用 Vulkan（不使用 OpenGL：部分 AMD OpenGL 驱动会在启动时崩溃）。`WGPU_BACKEND=vulkan` 强制使用 Vulkan。

### 如果 DSO2D15 频繁断开连接

在所有端口都是 USB 3.x 的笔记本电脑上，DSO2D15 会在 30 秒到 5 分钟之间从总线上掉线 - 即使完全没有数据传输、使用电池供电时也一样（Windows 会记录 Kernel-PnP 事件 1010：*"surprise removed as it is reported as missing on the bus"*）。**在笔记本和示波器之间加一个普通的 USB 2.0 集线器（Hub）即可解决。** `tools/idle_watch.ps1` 可以复现这个测试。

## 按键与鼠标

| | |
|---|---|
| Space / S | 运行-停止 / 单次（作用于示波器） |
| H、← / → | 冻结画面，在历史中前后翻看 |
| E | 导出（图表：选中的图表导出为 PNG） |
| F11 | 全屏 |
| F | 下一个视图（时域、时域 + FFT、FFT、XY、图表、伯德图） |
| Esc | 返回实时，取消选中测量，重置缩放 |
| Delete | 删除选中的测量 |
| F1 | 所有按键和鼠标操作 |
| Ctrl+K | 查找并执行命令 |
| Ctrl+Z | 撤销上一次更改（拖动的设置、自动设置、删除或移动的测量、删除的标记） |
| Ctrl + / Ctrl - / Ctrl 0 | 放大 / 缩小界面 / 100% |
| 拖动 1、2、M、T、▼ | 移动波形、触发电平、触发位置 |
| 滚轮、拖动 | 缩放和平移时间轴（频谱：频率；Shift+滚轮：dB 刻度） |
| 双击 / 右键 | 添加标记 / 删除标记或打开屏幕菜单 |
| 图表：V Z M N | 查看、框选缩放、标记 A/B、注释 |
| 图表：A、Backspace、Delete、C | 全部适应、撤销缩放、清除标记和注释、快照 |
| 图表：滚轮、Shift / Ctrl + 滚轮 | 缩放 x、y、两者；右键打开图表菜单 |

## 编译与运行

需要 [Rust](https://rustup.rs)（stable，MSVC 工具链）：

```bash
cargo build --release
```

在 `dist\` 中生成安装包和便携 exe（需要 WiX Toolset 5；两条准备命令见脚本开头）：

```powershell
tools\build_msi.ps1
```

```bash
target\release\HUSBB.exe
```

命令行参数，主要用于自动化：

```
--demo                       模拟示波器，不通过 USB 发送任何内容
--resource <VISA 名称>       使用指定的示波器，而不是找到的第一台
--view time|split|fft|xy|graphs|bode|figure|editor
                             以该视图启动
--dock scope|analysis|measure|generator|record
                             以侧边栏的该标签页启动
--bottom measurements|trend|decode
                             以屏幕下方的该标签页启动
--cursors track|voltage      启动时显示光标
--screenshot <文件.png>      在 --after 秒后（默认 8 秒）保存窗口截图并退出
--set theme=bugra|bugra-light|lab|hantek|graphite|midnight|paper
                             以此主题启动
--set harmonics=on           FFT 视图用柱状图显示谐波
--set setup=<文件.ron>       打开设置文件（示波器部分在连接后发送）
--set session=<文件.husbb>   打开已保存的会话
--set limit=<行>:<下限>:<上限>
                             测量表某一行的限值（1 = 第一行；其中一个边界可以为空）
--set remote=on|<端口>       允许本机脚本通过 TCP 控制 HUSBB（docs/REMOTE.md）
--set mathf=<公式>           由公式计算数学通道，例如 "ch1 * ch2"
--set mathunit=<单位>        其单位：V、A、W、Ω、V²、V/V、dB、°、%
<文件>                       打开会话（.husbb）或设置（.ron），与“打开方式”相同
--set bode=run               开始频率响应扫频
--set link=off               以关闭实时连接的状态启动（不向示波器发送任何内容）
--set name1=<名称>           CH1 的名称（name2、namem：CH2、MATH）
--set gate=record|screen|cursors
                             测量范围；--set cursors=<t1>,<t2> 和 --set zoom=<t1>,<t2>
                             设置时间光标和缩放（秒）
--set cycles=on              按周期统计
--set open=help|settings|commands
                             打开对话框；--set commands=<词> 预填命令搜索
--help, --version            本选项列表、版本号
```

`HUSBB_VISA=<路径>` 可显式指定 VISA 库（在 Linux 和 macOS 上，HUSBB 也会在常见位置查找 NI、R&S 和 Keysight 的 VISA）。设置 `HUSBB_PERF=1` 后，每 5 秒将帧率和每帧耗时写入日志（`husbb.log`）。

硬件检查（连接 DSO2D15 时）：

```bash
cargo run --example probe
```

```bash
cargo run --example link
```

单元测试（信号处理，以及从真实 DSO2D15 录制到 `tests/data` 的数据包）：

```bash
cargo test
```

## 目录结构

| | |
|---|---|
| `src/visa.rs` | VISA 绑定，运行时加载 |
| `src/protocol.rs` | `:WAVeform:DATA:DISP?` 数据流解析 |
| `src/scope.rs` | DSO2D15 命令与设置 |
| `src/acquire.rs` | 采集线程、live link、自动重连、演示数据源 |
| `src/demo.rs` | 模拟的 DSO2D15 |
| `src/props.rs` | 示波器与信号发生器设置、命令白名单 |
| `src/awg.rs` | 任意波形：形状、公式、文件、下载格式 |
| `src/expr.rs` | 公式：解析与计算，用于数学通道和信号发生器 |
| `src/decode.rs` | UART、I2C、SPI、CAN、LIN 和 1-Wire 解码 |
| `src/bode.rs` | 频率响应扫频、增益和相位、带宽和裕度 |
| `src/mask.rs` | 通过/失败模板：容差带、测试、CSV |
| `src/limits.rs` | 测量限值：边界、判定、失败日志 |
| `src/setup.rs` | 将示波器状态保存为设置及其恢复命令 |
| `src/session.rs` | 会话文件：历史记录及其设置（压缩） |
| `src/remote.rs` | 远程控制：SCPI 命令、本地 TCP 服务器 |
| `src/formats.rs` | TXT、JSON、NumPy 和 PDF 输出 |
| `src/measure.rs` | 测量、延迟与相位、数值格式化 |
| `src/spectrum.rs` | FFT、窗函数、峰值、THD / SNR / SINAD / ENOB |
| `src/dsp.rs` | 数学通道、低通滤波、sin(x)/x、统计 |
| `src/record.rs` | 记录、测量日志、WAV、参考波形文件 |
| `src/chart.rs` | 图表模型、坐标轴与刻度、统计、SVG / PNG / CSV 导出 |
| `src/ui/` | 窗口、屏幕（时域、FFT、XY）、侧栏、测量表、趋势 |
| `src/ui/graph.rs`、`plot.rs` | 图表工作区及交互式绘图 |
| `src/ui/bode.rs`、`mask_test.rs`、`limit_test.rs`、`setup_file.rs`、`session_file.rs`、`remote_ctl.rs` | 伯德图视图、模板测试、限值、设置文件和会话文件、远程命令 |
| `src/ui/theme.rs`、`icons.rs`、`widgets.rs` | 主题、图标集与控件 |
| `installer/`、`tools/build_msi.ps1` | Windows 安装包（WiX） |
| `docs/PROTOCOL.md` | 固件分析的结果 |
| `docs/MANUAL.md`、`docs/MANUAL.tr.md` | 用户手册（英文和土耳其文） |
| `docs/REMOTE.md`、`examples/remote.py` | 远程控制命令和 Python 客户端 |

## 如何做出来的

HUSBB 由 **Claude Opus 5.5 和 5.6** 构建。DSO2D15 的通信协议是通过对示波器的原始固件升级包和 Hantek 的 PC 软件进行逆向工程得到的 - 仅对文件做静态分析；没有向示波器写入或刷写任何内容。HUSBB 只发送前面板本身也能完成的操作。

## 致谢

此前的协议研究：[phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) 以及 [EEVblog DSO2000 讨论帖](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/)。功能灵感来自其他开源 Hantek 项目（未使用其代码）：[OpenHantek6022](https://github.com/OpenHantek/OpenHantek6022)、[OpenHantek](https://github.com/OpenHantek/openhantek)、[adapt-to-it/hantek-oscilloscope](https://github.com/adapt-to-it/hantek-oscilloscope)、[hantek1008py](https://github.com/mfg92/hantek1008py) 和 [hantek-dso2000-quick-fetch](https://github.com/phmarek/hantek-dso2000-quick-fetch)。字体：[Geist](https://github.com/vercel/geist-font)、[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) 和 [Liberation Serif](https://github.com/liberationfonts/liberation-fonts)，均采用 SIL Open Font License 1.1（`assets/fonts/OFL-*.txt`）。本项目与 Hantek 无关；本仓库不包含任何 Hantek 的软件或固件。

## 许可证

[MIT](LICENSE)

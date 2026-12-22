# Noema Fourier Benchmark

同一堂 11 分钟的傅里叶分析课，Noema 和 Manim 各做了一版。原始实验中，Noema 导出九章用时 **95.95 秒**，Manim 用时 **341.28 秒**。Noema 的离线渲染吞吐量为 Manim 的 **3.56 倍**，开发会话的总 Token 用量少 **29.02%**。

| 英文字幕版 · 1080p / 30 fps | Noema | Manim |
|---|---|---|
| 完整课程 | [下载正片 · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-Fourier-Benchmark/main/Fourier-Noema/noema/output/Fourier-Analysis.mp4) | [下载正片 · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-Fourier-Benchmark/main/comparison-videos/Manim-Fourier.mp4) |
| 精华剪辑 | [下载精华 · 02:30](https://raw.githubusercontent.com/luoluoduo218-png/Noema-Fourier-Benchmark/main/Fourier-Noema/comparison/highlights/Noema.mp4) | [下载精华 · 02:36](https://raw.githubusercontent.com/luoluoduo218-png/Noema-Fourier-Benchmark/main/comparison-videos/Manim-highlights.mp4) |

两版正片的章节起点一致。可以把两个播放器都停在 **03:00**，对照一千个旋转圆如何画出鲸鱼，再跳到 **07:15** 看图像滤波。精华片的剪辑不同，逐段比较建议用正片。视频为英文重制版，性能数据来自原始实验。

[如何使用](#如何使用) · [Noema 工程](Fourier-Noema/) · [基线数据](comparison-data/) · [复算脚本](compare.py)

![Noema 英文版傅里叶分析课程画面](Fourier-Noema/comparison/screenshots/focus.jpg)

## 如何使用

### 1. 看成片或复算原始数据

只看视频可直接使用上方链接。克隆后，Noema 正片在 [noema/output](Fourier-Noema/noema/output/)，Manim 正片和精华片在 [comparison-videos](comparison-videos/)。两版均为静音视频。

本地查看数据只需 Git 和 Python 3.10+，无需安装渲染引擎。仓库包含视频，请预留至少 2 GB 空间，构建另需空间。

~~~bash
git clone --depth 1 https://github.com/luoluoduo218-png/Noema-Fourier-Benchmark.git
cd Noema-Fourier-Benchmark
python3 compare.py
~~~

表头后的 26 行用例数据依次列出编号、Manim 秒数、Noema 秒数和加速比。以 F512 为例，9.662 秒除以 1.156 秒，按未舍入数据计算约为 8.36 倍。末尾给出 CPU、内存和 Token 汇总。运行前请保留原始文件。脚本会核对Noema 历史测试视频大小与逐帧记录，重新导出的文件可能无法通过这项核验。

### 2. 用 Noema 渲染第一章

以下示例适用于 Apple silicon Mac，在仓库根目录打开 Bash。先准备 Xcode 命令行工具、uv、rustup 及带 libx264 的 FFmpeg。为保留原始记录，先创建单独的工作副本。

~~~bash
git worktree add --detach ../fourier-demo HEAD
cd ../fourier-demo/Fourier-Noema
rustup toolchain install 1.100.0
export RUSTUP_TOOLCHAIN=1.100.0
uv venv --python 3.13
uv pip install --python .venv/bin/python -r requirements.txt
source env.sh
./build.sh
python benchmarks/scripts/run.py preview 1
open noema/scenes/preview1.mp4
~~~

预览为 640 × 360、3 fps。确认画面后，在同一目录导出 1080p、30 fps 的第一章。

~~~bash
python benchmarks/scripts/run.py final 1
open noema/output/final1.mp4
~~~

把章号换成 1 至 9 中的任意数字即可切换章节。要修改内容，先从 [film.rs](Fourier-Noema/noema/source/src/film.rs) 的章节分派找到对应函数。改动 Rust 源码或[字幕](Fourier-Noema/shared/subtitles/cues.txt)后重新运行 ./build.sh，再生成预览。[完整九章与合片流程](Fourier-Noema/README.md#rebuild)

### 3. 重跑 Noema 压力测试

在前面的 Fourier-Noema 工作副本中执行。以下命令会替换副本中的测试视频和部分报告。只想试跑一个用例时，执行 `python benchmarks/scripts/run.py bench E` 即可运行三次公式变换测试。正式计时请换用干净的副本，避免已完成的任务被跳过。

**Noema** 在 Fourier-Noema 目录执行，结果见 reports/benchmarks.csv。

~~~bash
python benchmarks/scripts/run.py bench BDEG
python benchmarks/scripts/run.py bench ACF
python benchmarks/scripts/summary.py
python benchmarks/scripts/verify.py tests
~~~

比较新结果时，按 case 对齐[Manim 历史基线](comparison-data/stress.csv) 和新生成的 reports/benchmarks.csv，计算 Manim 的 median_s 除以 Noema 的 elapsed_median。根目录的 compare.py 用于复核随仓库发布的历史测量。Noema 汇总会用历史值补充缺失任务，请先确认 benchmarks/raw-data 中有 78 次成功的压力测试记录。

## 测量范围

两份原始环境记录均为 Apple M6、12 核 CPU、24 GB 统一内存、macOS 27.2.1。正片均为 1920 × 1080、30 fps、19,800 帧。表中时间为各自选定的九个章节任务耗时之和，包含编码，不含编写、构建、返工、检查和拼接。仓库内可播放的正片为后来重新制作的英文版，压力测试视频保留自原始实验。

| 原始实验 | Manim | Noema |
|---|---:|---:|
| 正片九章耗时 | 341.28 s | 95.95 s |
| 正片离线吞吐量 | 58.02 fps | 206.36 fps |
| 逐章耗时更短 | 0/9 | 9/9 |
| 全部 78 次压力导出耗时之和 | 305.67 s | 204.30 s |
| 三次耗时中位数更短 | 4/26 | 22/26 |
| 中位吞吐量达到 60 fps | 21/26 | 23/26 |

离线吞吐量等于导出帧数除以任务耗时。60 fps 表示五秒素材在五秒内导出，交互延迟和播放流畅度需要单独测量。

## 两种架构如何生成一帧

**Noema** 的 [Rust 入口](Fourier-Noema/noema/source/src/main.rs) 按帧号计算时间。每个工作线程构建独立的 Page，把数学模型的输出写入 FrameScene 的绘制列表。四个库分别承担中间表示、数学计算、公式布局和 CPU 渲染。图像面板还使用项目自定义的像素传输。Rayon 每批并行计算五帧，按顺序将 RGBA 送入五线程 FFmpeg。时间直接决定场景状态，因此可以从指定帧开始求值。批次需要等待其中最慢的一帧。

**Manim** 的 Python 入口 也按时间求值，逐帧构建和更新对象，通过相机绘制并用 PyAV 编码。压力场景 使用 ModernGL 批量提交线段和点，曲面使用网格和着色器。这是一套经过优化的 Manim 实现。十万粒子用例中，批量提交点的路径表现突出。

**AI 参与的环节**包括编写场景、调用预览、读取数值检查和修改程序。Noema 将[数学模型](Fourier-Noema/noema/source/src/models.rs)、[数值探针](Fourier-Noema/noema/source/src/probe.rs)与[渲染任务](Fourier-Noema/benchmarks/scripts/run.py)分开，便于智能体单独核查计算结果。两套工程都提供验证脚本。目前缺少同一模型在多个独立任务上反复开发的实验，无法把 Token 差异单独归因于这些接口。

## 算力与内存

| 正片九章，按任务时间加权 | Manim | Noema |
|---|---:|---:|
| 平均 CPU 占用，100% 约为一个逻辑核 | 152.1% | 465.4% |
| 各章最高采样 RSS 的最大值 | 803.5 MiB | 1,755.7 MiB |

Manim 统计 Python 进程，CPU 计至最后一帧提交，未包含外部 Node 进程。Noema 合计渲染器与 FFmpeg 的采样值，共享页可能重复计入。这次实验中，Noema 的平均 CPU 占用更高，九章导出总耗时缩短了 245.34 秒。两侧统计边界不同，无法由这些数字判断总计算量或能效。GPU 采样不完整，缺少统一的功耗、焦耳、模型 FLOPs 和账单数据。

[Manim 性能记录](comparison-data/performance.csv) · [Noema 选定章节](Fourier-Noema/benchmarks/baseline/reports/chapters.csv) · [Manim 环境](comparison-data/environment.json) · [Noema 计量定义](Fourier-Noema/benchmarks/README.md)

## AI 开发会话

| Token | Manim | Noema |
|---|---:|---:|
| 输入 | 9,038,269 | 6,399,902 |
| 其中缓存输入 | 8,910,883 | 6,281,987 |
| 其中未缓存输入 | 127,386 | 117,915 |
| 输出 | 51,192 | 51,538 |
| **输入与输出合计** | **9,089,461** | **6,451,440** |

两次原始会话相差 **2,638,021 Token**，主要来自缓存输入。缓存已计入输入，推理已计入输出。总量不含后续英文版制作，也不能按同一比例折算费用或推理算力。[Manim 用量汇总](comparison-data/tokens.json) · [Noema 用量快照](Fourier-Noema/reports/usage.json)

## 哪些场景更快

每个用例导出三次，每次 300 帧，1080p、60 fps。下表为各组内单个用例加速比的最小值到最大值。加速比等于 Manim 耗时中位数除以 Noema 耗时中位数。大于 1 表示 Noema 更快。

| 组别 | 规模 | Noema 胜出 | 加速比 |
|---|---|---:|---:|
| A 旋转圆 | 100–5,000 | 5/5 | 1.48–2.78× |
| B 动态折线 | 1,000–100,000 点 | 4/4 | 1.77–2.20× |
| C 动态曲面 | 32²–512² | 3/5 | 0.82–1.08× |
| D 粒子 | 1,000–100,000 | 2/4 | 0.25–2.53× |
| E 公式变换 | 五行公式 | 1/1 | 2.17× |
| F FFT 图像滤波 | 256²–1,024² | 3/3 | 4.59–9.97× |
| G 动态标签 | 10–200 | 4/4 | 2.08–4.49× |

26 个比值的中位数为 **2.12×**，按全部任务总耗时计算为 **1.50×**。差异来自耗时较长的用例权重。以 D100000 为例，Manim 用 3.92 秒，Noema 用 15.44 秒，Manim 的吞吐量约为 Noema 的 3.94 倍。Noema 的另三个落后项为 D50000、C256、C512。18 项中 Noema 最慢一次也快于 Manim 最快一次。每项只有三次观测，接近 1 的差异应谨慎解读。

[Manim 三次数据](comparison-data/stress.csv) · [Noema 三次汇总](Fourier-Noema/reports/benchmarks.csv)

## 比较边界与复现

- 原始 Manim 使用 x264 CRF 16，Noema 使用 CRF 17。输入素材、字幕、几何细节和编码线程有差异。Noema 正片可省略亚像素小圆，压力测试 A 关闭了这一优化。双方没有统一的盲评或逐像素等价验收。
- [Manim 批次日志](comparison-data/order.csv)的 76 项中，有 47 项与 Noema 任务时间窗重叠。记录不能确定是否共享同一台物理设备，无法排除资源竞争。英文版 Manim 章节另有并发，不能将其累计进程耗时当作整片等待时间。
- 这些数据描述两套具体实现。要分离架构、并行度与编码的影响，下一轮应统一素材、视觉验收和编码参数，在空闲设备上交替运行，分别测量单线程、多线程、无编码渲染和完整导出。

在仓库根目录运行以下命令即可核验归档并复算。脚本只需 Python 3 标准库，读取原始记录，不启动渲染。

~~~sh
(cd comparison-data && shasum -a 256 -c SHA256SUMS)
(cd Fourier-Noema && shasum -a 256 -c SHA256SUMS)
python3 compare.py
~~~

重新渲染请在独立副本中按 [Noema 构建说明](Fourier-Noema/README.md#rebuild) 操作。历史记录与当前英文版有各自的测量范围。

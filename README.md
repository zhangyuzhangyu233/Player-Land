<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/banner-night.svg">
  <img src="docs/banner-day.svg" width="100%" alt="Player Land · 一座播放岛，装下电影与音乐。">
</picture>

<div align="center">

<img src="assets/player-land.png" width="108" alt="Player Land Logo" />

**Player Land** 是一款用 Rust 编写的 Windows 开源影音播放器。

看电影时，进度沿播放岛的边缘走。听歌时，流光随律动在黑曜玻璃边缘呼吸，最小化窗口即可把同步歌词留在桌面上。

[![Release](https://img.shields.io/github/v/release/zhangyuzhangyu233/Player-Land?style=flat-square&color=21b49b)](https://github.com/zhangyuzhangyu233/Player-Land/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D4?style=flat-square)](https://github.com/zhangyuzhangyu233/Player-Land/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Rune%20%2B%20libmpv-orange?style=flat-square)](https://github.com/zhangyuzhangyu233/Player-Land)
[![License: Apache-Not-Claude 2.0](https://img.shields.io/badge/license-Apache--Not--Claude%202.0-blue?style=flat-square)](LICENSE)

[下载安装包](https://github.com/zhangyuzhangyu233/Player-Land/releases/latest) · [界面与动效预览](#界面与动效预览) · [为什么选 Player Land](#为什么选择-player-land) · [从源码构建](#从源码构建)

</div>

---

## 界面与动效预览

### 音乐流光、动态歌词与桌面悬浮音乐岛

<p align="center">
  <img src="docs/screenshots/music-page.jpg" width="92%" alt="音乐播放页：随封面取色的黑曜流光控制坞与同步歌词" /><br/>
  <sub>音乐专属模式：专辑封面实时取色驱动舞台流光与「上黑下透」液态玻璃控制坞，边沿光纤随真实音频频谱律动呼吸</sub>
</p>

| 实时音频流光与控制坞形变（动图） | 收起态黑曜流光胶囊 |
| :---: | :---: |
| <img src="docs/screenshots/music-flow-demo.gif" alt="音乐流光与控制坞展开收起动图" /> | <img src="docs/screenshots/music-flow-capsule.jpg" alt="音乐播放页收起态流光胶囊" /> |

| 桌面悬浮灵动音乐岛（展开态） | 桌面悬浮灵动音乐岛（收起态） | 10 段实时均衡器（支持三级作用域） |
| :---: | :---: | :---: |
| <img src="docs/screenshots/audio-island.png" alt="桌面悬浮灵动音乐岛展开态与流光" /> | <img src="docs/screenshots/audio-island-mini.png" alt="桌面悬浮灵动音乐岛收起态与流光" /> | <img src="docs/screenshots/equalizer-panel.jpg" alt="10 段实时均衡器" /> |

### 视频灵动播放岛与分体水滴画中画

<p align="center">
  <img src="docs/screenshots/island-demo.gif" width="88%" alt="视频灵动播放岛展开收起与自适应取色动图" /><br/>
  <sub>视频播放岛：画面自适应取色、顺时针边缘进度环、弹簧形变控制坞与动态图标交互</sub>
</p>

| 收起态灵动播放岛 | 展开态控制坞与液态音量条 | 极简水滴分体画中画 |
| :---: | :---: | :---: |
| <img src="docs/screenshots/playing-island.jpg" alt="收起态灵动播放岛" /> | <img src="docs/screenshots/expanded-dock.jpg" alt="展开态控制坞与液态音量条" /> | <img src="docs/screenshots/pip-split.jpg" alt="分体水滴画中画" /> |

### 「一切皆可搜」全局 Omnibox、液态玻璃设置与灵动更新岛

| 全新黑曜流光标志（浅色首页） | 全新黑曜流光标志（深色首页） | 「一切皆可搜」全局 Omnibox |
| :---: | :---: | :---: |
| <img src="docs/screenshots/welcome-light.jpg" alt="浅色首页与全新标志" /> | <img src="docs/screenshots/welcome-dark.jpg" alt="深色首页与全新标志" /> | <img src="docs/screenshots/omnibox-search.jpg" alt="全局 Omnibox 搜索" /> |

| 液态玻璃设置中心（浅色） | 关于与新标志（深色液态玻璃） | 灵动更新岛 |
| :---: | :---: | :---: |
| <img src="docs/screenshots/settings-appearance.jpg" alt="液态玻璃外观设置" /> | <img src="docs/screenshots/settings-about.jpg" alt="深色液态玻璃关于页" /> | <img src="docs/screenshots/update-island.jpg" alt="液态玻璃灵动更新岛" /> |

| 实验性语音听写（浅/深色流光声波 · 动图） | 灵动更新岛形变与流式下载（动图） |
| :---: | :---: |
| <img src="docs/screenshots/voice-demo.gif" alt="实验性语音听写动图" /> | <img src="docs/screenshots/update-demo.gif" alt="灵动更新岛展开与下载动图" /> |

---

## 为什么选择 Player Land？

市面上的老牌播放器（如 PotPlayer）功能堆叠多年但交互陈旧、右键菜单层级极深、默认皮肤厚重；系统自带的 Windows 媒体播放器则启动偏慢、格式与高码率 4K 兼容和操控体验都较为克制。**Player Land** 从零围绕两个核心目标打造：

### 1. 同源视频（尤其是 4K）更快的加载与起播速度

- **纯原生零壳层开销**：界面完全由 **Rust + Rune GPU UI** 原生绘制，不含任何 Electron / WebView2 / CEF 运行时，双击即开、内存克制。
- **D3D11 → D3D12 零拷贝共享纹理**：解码内核基于 **libmpv + D3D11VA 硬件解码**，视频帧通过共享纹理直接交给 Rune 的 Direct3D 12 管线合成，减少不必要的 CPU 回读与冗余转场开销。
- **实测体验对比**：在同一台 Windows 设备上打开同样的本地视频（尤其是 **4K HEVC / H.264 高码率片源**）时，**Player Land 的加载与首帧出画速度明显快于 PotPlayer，更远快于 Windows 媒体播放器**（具体耗时随磁盘速度、片源编码与显卡驱动而异）。
- **静默节能**：视频或音频暂停时 UI 自动进入 **0 空闲重绘** 状态，不白白占用 GPU。

### 2. 更现代、更克制的液态玻璃交互体验

- **通透且高可读的 Liquid Glass 材质**：融合连续曲面光学微模糊、边缘色散高光与「上黑下透」音乐控制岛设计，在浅色/深色主题与复杂桌面壁纸上依然清晰锐利；外观页内置完整玻璃调参面板。
- **标志性「灵动播放岛」与音乐流光**：
  - **收起态**是居中的一体化胶囊，进度沿胶囊轮廓顺时针推进；音乐模式下边缘环绕随真实音频频谱律动的光纤流光。
  - **展开态**平滑弹簧形变为完整控制坞，所有按键、悬停底板与动态图标（播放/暂停连续变形、音量声波、快进快退脉冲、播放顺序图标）连贯响应。
  - **轻反馈原地呈现**：调音量（带 iOS 式拉满/拉到底回弹拉伸）、快进快退、切换倍速/顺序/片源、暂停/播放全部直接融合在同一颗岛上。
- **「一切皆可搜」全局 Omnibox**：首页、播放坞与桌面音乐岛内置统一搜索体验，跨最近播放、播放列表、媒体标签、29 项设置（支持行内直接调节）与常用指令一框直达。
- **全场景灵动右键菜单**：覆盖播放舞台、首页历史/播放列表、侧边栏、后台迷你岛与画中画窗口，支持光标原点绽放动画、边缘自动翻转与持久化移除。
- **双轨最小化悬浮体验**：最小化时**视频自动路由为分体水滴画中画**，**音频自动路由为桌面悬浮灵动音乐岛**（支持逐字轮转 / 整行翻涌歌词动效、拖放播放与窗口尺寸记忆）。

### 直观对比

| 维度 | Player Land | PotPlayer | Windows 媒体播放器 |
| --- | --- | --- | --- |
| UI 架构 | 原生 Rust + Rune（GPU 渲染） | 传统 Win32 界面 + 皮肤引擎 | WinUI / 系统组件栈 |
| 4K 同源视频加载 | **极快**（直连 libmpv + 共享纹理） | 较快，受插件与初始化配置影响 | 偏慢，依赖系统解码扩展 |
| 交互与视觉 | 液态玻璃灵动岛、音频流光、全局 Omnibox | 功能极全但菜单深、默认观感陈旧 | 简洁但功能与操控偏基础 |
| 画中画 / 悬浮 | 分体水滴画中画 + 悬浮灵动音乐岛 | 需手动置顶与调整无边框窗口 | 基础迷你窗口 |
| 音乐与歌词 | 黑胶唱片、动态歌词（LRCLIB）、频谱流光 | 需额外配置或插件 | 无同步歌词与黑胶交互 |
| 均衡器 | 10 段实时 EQ（全局 / 播放列表 / 单文件）+ 预设池导入 | 内置均衡器（配置分散） | 基础均衡器 |
| 广告 / 弹窗 | **无** | 需注意安装与更新渠道 | 无 |

---

## 核心功能

- **多格式影音内核**：基于 `libmpv`，内置常用解封装、字幕渲染与硬件解码（D3D11VA），无需额外安装解码包或商店扩展；自动拦截误拖入的压缩包等非媒体文件。
- **液态玻璃与灵动播放岛**：连续曲面光学微模糊材质、收起态进度环、展开态工具组、音量液态填充与边界回弹、进度条上拉精调、静默快捷键唤醒。
- **「一切皆可搜」与媒体库**：一框检索本地媒体、内嵌标签、播放列表与设置项；支持自定义首页快捷图标、后台播放常驻迷你岛、自适应左侧播放列表与全场景右键菜单。
- **音乐专属模式**：Apple Music 灵感滚动歌词（支持本地 LRC 与 LRCLIB 自动匹配缓存）、逐字轮转/整行翻涌歌词动效、黑胶拖动调进度、随封面取色与真实频谱呼吸的流光系统。
- **10 段实时均衡器**：支持**全局 / 按播放列表 / 按单文件**三级作用域，自带防破音前级；内置预设池支持保存自定义预设、本地文件导入与兼容 AutoEQ / EqualizerAPO 格式。
- **默认隐藏的实验性通道**：在「设置 → 关于」连续点击版本号 5 次并确认风险提示后，可解锁实验性页面（含内置 Windows 离线语音听写、自定义云端 ASR 接口模块与 RC 候选更新通道），随时可一键关闭。
- **灵动更新岛与弹窗式设置**：原生双栏液态玻璃设置弹窗、子项即时搜索、顶部液态玻璃流光更新岛（流式下载、校验并自动重启更新）。

---

## 安装与使用

前往 [**GitHub Releases**](https://github.com/zhangyuzhangyu233/Player-Land/releases/latest) 下载：

- **安装包（推荐）**：`PlayerLand-0.1.5-Windows-x64-Setup.exe` — 原生 Win32 安装向导，支持自定义路径、桌面与开始菜单快捷方式及标准卸载。
- **便携版**：`PlayerLand-0.1.5-Windows-x64-Portable.zip` — 解压即用，保留主程序与 `libmpv-2.dll` 在同一目录即可，支持应用内自动更新。
- **可选语音组件**：`player-land-voice-windows-x64.exe` — 仅在使用实验性自定义云端/本地 ASR 接口时按需下载（Windows 离线听写已内置主程序）。

> 启动后可将视频、音频或文件夹直接拖入窗口播放，或按 `Ctrl+O` 打开文件、`F2` 打开设置、`F1` 查看完整快捷键列表。

### 常用快捷键

| 操作 | 快捷键 |
| --- | --- |
| 播放 / 暂停 | `空格` |
| 快退 / 快进 | `←` / `→`（可在设置中调整步长） |
| 逐帧后退 / 前进 | `,` / `.` |
| 上一个 / 下一个 | `PageUp` / `PageDown` 或 `Shift+←/→` |
| 切换播放顺序 | `L` |
| A-B 区间循环 | `A` |
| 画面旋转 90° | `R` |
| 调节音量 / 静音 | 滚轮 / `↑` `↓` / `M` |
| 减速 / 加速 / 恢复 1.0× | `[` / `]` / `\` |
| 画中画 / 灵动音乐岛 | `P` |
| 字幕与音轨 / 均衡器 / 播放信息 | `S` / `E` / `I` |
| 全屏 / 显示或隐藏控制栏 | `F` 或双击画面 / 单击画面 |
| 打开文件 / 返回首页 / 设置 / 帮助 | `Ctrl+O` / `Ctrl+W` / `F2` / `F1` |

---

## 项目结构

```text
├── IslandPreview/          # Player Land 主桌面应用（Rust + Rune GPU UI）
│   ├── src/
│   │   ├── ui/             # 液态玻璃合成、播放岛、音乐页、音乐岛、画中画、右键菜单、设置与更新岛
│   │   ├── video/          # D3D11 / D3D12 共享纹理视频渲染与画面取色采样
│   │   ├── voice/          # 进程内 Windows 离线听写与本地媒体热词
│   │   ├── eq_store.rs     # 10 段均衡器预设池与作用域存储
│   │   ├── lyrics.rs       # 本地 LRC 解析与 LRCLIB 在线歌词缓存
│   │   ├── updater.rs      # 应用内更新检查、RC 通道与自动重启
│   │   └── library.rs      # 播放列表、最近播放与严格媒体文件识别
│   └── installer/          # 原生零依赖 Rust Win32 安装向导
├── crates/ktp-core/        # 独立播放内核（libmpv 封装、FFmpeg 均衡器与频谱分析）
├── experimental/           # 可选实验性组件（player-land-voice 独立语音 API 模块）
├── assets/                 # Player Land 新版图标（PNG / SVG / ICO）与 Windows 资源文件
├── tools/                  # 图标/横幅生成脚本、构建脚本与第三方许可声明
└── docs/screenshots/       # README 与 Release 展示截图和动图
```

---

## 从源码构建

环境要求：**Windows x64**、PowerShell 7、支持 zstd/7z 的 `tar.exe`（无需手动安装 Visual Studio、FFmpeg 或系统解码包）。

1. 首次准备工具链与依赖（下载并校验 SHA-256 至 `.build/`）：
   ```powershell
   ./tools/build.ps1
   ```
2. 构建并测试 **Player Land** 桌面端：
   ```powershell
   ./IslandPreview/build.ps1 -Test -Package
   ```
3. 封装单文件 Windows 安装包与便携版 ZIP：
   ```powershell
   ./IslandPreview/build-installer.ps1 -SkipBuild
   ```

使用 Node.js 22 或更新版本，在仓库根目录执行 `node tools/prism-island.mjs` 生成应用图标与首页标志，再执行 `node tools/banner.mjs` 同步深浅色横幅。

---

## 开源许可与致谢

- Player Land 自身源代码采用 [**Apache-Not-Claude License 2.0**](LICENSE)（基于 Apache License 2.0，附加 **第 10 条 No-Claude 条款**：禁止使用 Anthropic 的 Claude 模型及 Claude Code 等相关工具编写、修改、贡献或训练本项目的代码与衍生作品；Copyright © 2026 **Kennie**）。
- Windows 发布包中随附的 `libmpv-2.dll` 等第三方组件遵循其上游协议（包括 **GPL** / **LGPL** 等），完整许可文本随发布包置于 `Notices/` 目录与本仓库 [tools/notices/](tools/notices/)。
- 感谢以下优秀开源项目与团队：
  - **特别鸣谢 [Anomaly](https://github.com/anomalyco)（[OpenCode](https://github.com/anomalyco/opencode)）团队**：衷心感谢他们开源并持续打磨 [Rune](https://github.com/anomalyco/rune) 原生跨平台 GPU 界面框架，没有他们的出色工作，就没有 Player Land 流畅灵动的交互与渲染体验。
  - [mpv / libmpv](https://github.com/mpv-player/mpv) 与 [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake) — 音视频解封装、硬件解码与字幕内核
  - [FFmpeg](https://ffmpeg.org/) (`libavfilter`) — 10 段双二阶均衡器与防破音前级音频管线
  - [LRCLIB](https://lrclib.net/) — 开放同步歌词数据源
  - [AutoEQ](https://github.com/jaakkopasanen/AutoEq) / EqualizerAPO — 兼容预设导入格式

---

<div align="center">
  Made with care by <a href="https://github.com/zhangyuzhangyu233"><b>Kennie</b></a>
</div>

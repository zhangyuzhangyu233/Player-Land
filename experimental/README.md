# Player Land Experimental Modules

`experimental/` 存放 Player Land 的**按需可选实验性功能模块**。

为了保持主程序 `Player Land` 极致轻量与低内存占用，所有实验性功能均独立拆分为按需模块，不会强制打包进主程序。用户可以在软件内 **设置 → 实验性** 按需完成：

- **下载并安装**：从 GitHub 仓库/Release 拉取对应模块（或从本地手动导入）；
- **启动 / 停用**：随时开启或关闭模块功能及入口图标；
- **彻底卸载**：一键终止模块进程并清除 `%LOCALAPPDATA%\KTP-Island\experimental\<module-id>\` 下的全部文件，不留残留。

## 当前可用模块

| 模块 ID | 名称 | 目录 | 说明 |
| --- | --- | --- | --- |
| `voice-input` | 语音输入 (AI 听写) | [`voice-input/`](./voice-input/) | 为一切皆可搜与桌面音乐岛搜索框提供固定语音按钮，原生采集麦克风并接入用户自定义 OpenAI 兼容语音听写 API |

## 本地自行编译

每个实验性模块都是独立的零外部依赖 Rust 工程，可在模块目录直接编译：

```powershell
cd experimental/voice-input
cargo build --release
```

编译产物 `player-land-voice.exe` 可直接在 Player Land **设置 → 实验性 → 本地导入** 中加载使用。

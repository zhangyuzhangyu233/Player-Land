# Player Land 实验性语音听写

在「设置 → 实验性」安装并启用语音听写，或直接通过 npm 一键安装到本机模块目录：

```bash
npx player-land-voice
```

启用后，首页和桌面音乐岛的搜索框会出现语音按钮。说出「搜索海边日落」，搜索框会显示正在识别的文字。说完停顿或点击波形后，播放器用「海边日落」查找媒体。按 Esc 可以取消并恢复原来的查询。

## 识别方式

**Windows 离线**是默认选项。点击「检测引擎」可以用静音检查本机语音包，无需密钥。模块通过 Windows PowerShell 和 .NET Framework 的 System.Speech 调用桌面识别引擎，优先选择简体中文。离线模式不向识别进程传入 API Key，也不会自动切换到云端。机器缺少语音包，或系统策略阻止运行 Windows PowerShell 时，设置中会显示错误。

**自定义 API** 由用户主动选择。「测试连接」会发送约 0.35 秒的静音，服务商可能计费。支持以下接口。

- [DeepSeek 语音识别](https://api-docs.deepseek.com/guides/asr/) 填写 `https://api.deepseek.com` 和 API Key 即可。说完后向 `/v1/tools/asr` 提交一次完整 WAV，仅使用 `file` 字段。原先保存的聊天模型名会保留，听写时不会发送。
- OpenAI 兼容的 `/audio/transcriptions`、支持音频的 `/chat/completions` 和 Google Gemini / Vertex `:generateContent` 需要填写支持该协议的模型名。除 DeepSeek 外，这些适配器可能在录音期间多次发送音频片段以生成临时文字。
- 使用本机 Whisper 服务时，可以填写 `http://127.0.0.1:8000/v1/audio/transcriptions` 等实际服务地址。本机回环服务允许留空密钥。

录音由 WinMM 采集，采样格式为 16 kHz 单声道 16 位 PCM，最多 60 秒。正常听写在内存中传输音频。切换识别方式保留原有 API 配置，配置仍由播放器保存在本机模块目录内的 `config.ini`，卸载模块会清除该目录。

## 开发与自测

主程序与可选组件共享 `src/endpoint.rs`，通过标准输入输出按行通信。运行仓库根目录的 `& ".\IslandPreview\build.ps1" -Test` 可测试并编译两者。打包后的组件位于 `experimental/voice-input/dist/player-land-voice.exe`。

```powershell
$voice = ".\experimental\voice-input\dist\player-land-voice.exe"
& $voice --version
& $voice --list-mics
& $voice --endpoint windows-offline --test
```

使用 `--endpoint windows-offline --test-pcm` 可通过二进制标准输入回放 16 kHz 单声道 s16le 原始 PCM，以 EOF 结束，不打开麦克风。仅在 `playback-test` 构建中，将 `KTP_ISLAND_DEMO`、`KTP_VOICE_DEMO` 设为 1，并用 `KTP_VOICE_TEST_PCM` 指定该原始文件路径，可录制真实离线听写演示。测试媒体库包含「海边日落」和「海边清晨」两个示例条目。

正常录音由主程序发送 `STOP` 或 `CANCEL`。模块发出 `READY`、`LEVEL`、`PARTIAL`、`TRANSCRIBING`，并以 `RESULT`、`IDLE_TIMEOUT` 或 `ERROR` 结束。每条 `PARTIAL` 包含当前完整假设，下一条会替换先前的文字。

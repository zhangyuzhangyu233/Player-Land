# Player Land (`player-land`)

Windows 原生 Rust + Apple Liquid Glass 影音播放器（npm 快速启动与安装器）。

## 快速使用

```bash
# 免安装快速下载缓存并启动 Player Land（支持直接传入本地音视频文件或流媒体链接）
npx player-land@rc
npx player-land@rc "D:\Movies\demo.mp4"

# 下载并启动官方 Windows 图形安装向导（Setup.exe）
npx player-land@rc --install

# 强制拉取当前标签的最新补丁包
npx player-land@rc --update

# 按需安装独立可选的自定义 API 语音听写模块
npx player-land-voice
```

或全局安装：

```bash
npm install -g player-land@rc
player-land
```

## 常用参数

- `--install`：下载并运行 `PlayerLand-<version>-Windows-x64-Setup.exe` 安装向导
- `--update`：忽略本地缓存，强制重新下载该标签最新补丁包
- `--tag <v0.1.5-rc1>`：指定要启动或安装的 GitHub Release 标签
- `--clean-cache`：清理本地缓存的便携版文件（`%LOCALAPPDATA%\PlayerLand\npm-cache`）
- `--version` / `--help`：查看版本与帮助

开源仓库：<https://github.com/zhangyuzhangyu233/Player-Land>

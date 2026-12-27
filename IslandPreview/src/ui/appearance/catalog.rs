use super::super::*;
use crate::SettingsTab;
use rune::Icon;

pub(super) struct TabMeta {
    pub(super) tab: SettingsTab,
    pub(super) key: &'static str,
    pub(super) title: &'static str,
    pub(super) summary: &'static str,
    pub(super) badge_rgb: u32,
    pub(super) glyph: &'static Icon,
}

pub(super) const TABS: [TabMeta; 7] = [
    TabMeta {
        tab: SettingsTab::Appearance,
        key: "tab-appearance",
        title: "外观",
        summary: "主题色彩、界面字号、液态玻璃材质与动效",
        badge_rgb: 0x3b82f6,
        glyph: &APPEARANCE,
    },
    TabMeta {
        tab: SettingsTab::Island,
        key: "tab-island",
        title: "播放岛",
        summary: "控制栏显隐、音量胶囊与悬浮播放",
        badge_rgb: 0x7c5cff,
        glyph: &MARK,
    },
    TabMeta {
        tab: SettingsTab::Playback,
        key: "tab-playback",
        title: "播放",
        summary: "播放顺序、快进步长、均衡器与歌词",
        badge_rgb: 0xf43f5e,
        glyph: &FILM,
    },
    TabMeta {
        tab: SettingsTab::Library,
        key: "tab-library",
        title: "媒体库",
        summary: "播放列表、播放历史与默认配置",
        badge_rgb: 0x10b981,
        glyph: &FOLDER,
    },
    TabMeta {
        tab: SettingsTab::Experimental,
        key: "tab-experimental",
        title: "实验性",
        summary: "前沿功能与交互实验室，可按需开启或关闭",
        badge_rgb: 0x8b5cf6,
        glyph: &FLASK,
    },
    TabMeta {
        tab: SettingsTab::Help,
        key: "tab-help",
        title: "帮助",
        summary: "键盘快捷键与播放交互说明",
        badge_rgb: 0x14b8a6,
        glyph: &KEYBOARD,
    },
    TabMeta {
        tab: SettingsTab::About,
        key: "tab-about",
        title: "关于",
        summary: "版本信息、应用内更新与开源鸣谢",
        badge_rgb: 0x64748b,
        glyph: &INFO,
    },
];

pub(super) fn visible_tabs(experimental_mode: bool) -> Vec<&'static TabMeta> {
    TABS.iter()
        .filter(|m| experimental_mode || m.tab != SettingsTab::Experimental)
        .collect()
}

pub(super) fn tab_meta(tab: SettingsTab) -> &'static TabMeta {
    TABS.iter()
        .find(|m| m.tab == tab)
        .unwrap_or(&TABS[0])
}

pub(super) fn visible_tab_index(tab: SettingsTab, experimental_mode: bool) -> usize {
    visible_tabs(experimental_mode)
        .iter()
        .position(|m| m.tab == tab)
        .unwrap_or(0)
}

pub(crate) fn tab_by_shortcut(digit: char, experimental_mode: bool) -> Option<SettingsTab> {
    let idx = digit.to_digit(10)?.checked_sub(1)? as usize;
    visible_tabs(experimental_mode).get(idx).map(|m| m.tab)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingItem {
    Scheme,
    Accent,
    Glass,
    PinSearchActions,
    Motion,
    TextScale,
    Delay,
    VolumeCompact,
    VolumePercent,
    StartExpanded,
    QuietKeys,
    PlayOrder,
    JumpSecs,
    VolumeStep,
    WheelVolume,
    RememberPosition,
    LinkFolder,
    ClearRecent,
    ResetSettings,
    HelpPlaybackKeys,
    HelpWindowKeys,
    HelpTips,
    MinimizeToMini,
    LyricMotion,
    OnlineLyrics,
    Equalizer,
    BackgroundPlayback,
    AboutOverview,
    AboutCredits,
    VoiceInput,
}

pub(super) struct CatalogEntry {
    pub(super) item: SettingItem,
    pub(super) tab: SettingsTab,
    pub(super) title: &'static str,
    pub(super) keywords: &'static str,
}

/// Ordered search catalog (index positions are stable identifiers for sidebar search results).
pub(super) const INDEX: [CatalogEntry; 30] = [
    CatalogEntry {
        item: SettingItem::Scheme,
        tab: SettingsTab::Appearance,
        title: "窗口主题",
        keywords: "外观 窗口主题 浅色 深色 暗黑 跟随系统 主题 theme dark light scheme appearance",
    },
    CatalogEntry {
        item: SettingItem::Accent,
        tab: SettingsTab::Appearance,
        title: "强调色",
        keywords: "外观 强调色 配色 颜色 跟随画面 系统 薄荷 自定义 rgb hex 取色 accent color appearance",
    },
    CatalogEntry {
        item: SettingItem::Glass,
        tab: SettingsTab::Appearance,
        title: "透明材质",
        keywords: "外观 透明材质 液态玻璃 半透明 模糊 磨砂 折射 色散 高光 暗底 流光 调参 玻璃 背景 材质 liquid glass blur refraction dispersion rim tint flow appearance",
    },
    CatalogEntry {
        item: SettingItem::Motion,
        tab: SettingsTab::Appearance,
        title: "界面动效",
        keywords: "外观 界面动效 动画 弹簧 过渡 缩放 减弱动态效果 动效 音乐 流光 律动 motion animation appearance",
    },
    CatalogEntry {
        item: SettingItem::TextScale,
        tab: SettingsTab::Appearance,
        title: "界面字号",
        keywords: "外观 界面字号 字号 字体 大小 缩放 紧凑 标准 舒适 大号 font size text scale typography appearance",
    },
    CatalogEntry {
        item: SettingItem::Delay,
        tab: SettingsTab::Island,
        title: "播放时自动隐藏",
        keywords: "播放岛 灵动岛 播放时自动隐藏 隐藏 延迟 指针 静止 收起 控制栏 delay hide idle island",
    },
    CatalogEntry {
        item: SettingItem::VolumeCompact,
        tab: SettingsTab::Island,
        title: "音量栏自动收起",
        keywords: "播放岛 灵动岛 音量栏自动收起 音量 胶囊 液态 隐藏时间 volume compact island",
    },
    CatalogEntry {
        item: SettingItem::VolumePercent,
        tab: SettingsTab::Island,
        title: "展开态显示音量百分比",
        keywords: "播放岛 灵动岛 展开态显示音量百分比 音量 百分比 进度条 数字 volume percent island",
    },
    CatalogEntry {
        item: SettingItem::StartExpanded,
        tab: SettingsTab::Island,
        title: "开播默认展开控制栏",
        keywords: "播放岛 灵动岛 开播默认展开控制栏 展开 折叠 初始 打开视频 start expanded island",
    },
    CatalogEntry {
        item: SettingItem::QuietKeys,
        tab: SettingsTab::Island,
        title: "静默快捷键唤醒",
        keywords: "播放岛 灵动岛 静默快捷键唤醒 静默 标题栏 底部 小岛 唤醒 quiet keys island",
    },
    CatalogEntry {
        item: SettingItem::PlayOrder,
        tab: SettingsTab::Playback,
        title: "默认播放顺序",
        keywords: "播放 默认播放顺序 顺序 列表循环 单集循环 单曲循环 随机播放 循环 随机 order loop shuffle playback",
    },
    CatalogEntry {
        item: SettingItem::JumpSecs,
        tab: SettingsTab::Playback,
        title: "快进 / 快退步长",
        keywords: "播放 快进 快退 步长 秒 方向键 跳过 jump seek forward rewind playback",
    },
    CatalogEntry {
        item: SettingItem::VolumeStep,
        tab: SettingsTab::Playback,
        title: "音量调节步进",
        keywords: "播放 音量调节步进 音量 步进 百分比 上下键 滚轮 volume step playback",
    },
    CatalogEntry {
        item: SettingItem::WheelVolume,
        tab: SettingsTab::Playback,
        title: "鼠标滚轮调节音量",
        keywords: "播放 鼠标滚轮调节音量 滚轮 音量 wheel volume playback",
    },
    CatalogEntry {
        item: SettingItem::RememberPosition,
        tab: SettingsTab::Playback,
        title: "记录播放进度",
        keywords: "播放 记录播放进度 进度 记忆 历史 封面 缩略图 remember position playback",
    },
    CatalogEntry {
        item: SettingItem::LinkFolder,
        tab: SettingsTab::Library,
        title: "播放列表",
        keywords: "媒体库 播放列表 项目 关联 文件夹 流媒体 链接 扫描 本地 playlist project stream folder library",
    },
    CatalogEntry {
        item: SettingItem::ClearRecent,
        tab: SettingsTab::Library,
        title: "最近播放记录",
        keywords: "媒体库 最近播放记录 清空 历史 记录 缓存 recent history clear library",
    },
    CatalogEntry {
        item: SettingItem::ResetSettings,
        tab: SettingsTab::Library,
        title: "恢复默认设置",
        keywords: "媒体库 恢复默认设置 重置 还原 默认 配置 reset default library",
    },
    CatalogEntry {
        item: SettingItem::HelpPlaybackKeys,
        tab: SettingsTab::Help,
        title: "播放与控制快捷键",
        keywords: "帮助 播放与控制快捷键 快捷键 空格 暂停 快进 快退 上一个 下一个 循环 随机 逐帧 旋转 ab 音量 静音 倍速 shortcut help",
    },
    CatalogEntry {
        item: SettingItem::HelpWindowKeys,
        tab: SettingsTab::Help,
        title: "窗口与文件快捷键",
        keywords: "帮助 窗口与文件快捷键 快捷键 全屏 画中画 pip 字幕 音轨 播放信息 打开 返回首页 设置 esc ctrl f1 f2 shortcut help",
    },
    CatalogEntry {
        item: SettingItem::HelpTips,
        tab: SettingsTab::Help,
        title: "交互技巧",
        keywords: "帮助 交互技巧 进度精调 精调 灵动岛 拖放 外挂字幕 压缩包 流媒体 tips help",
    },
    CatalogEntry {
        item: SettingItem::MinimizeToMini,
        tab: SettingsTab::Island,
        title: "最小化按钮转为悬浮播放",
        keywords: "播放岛 灵动岛 最小化 画中画 音乐岛 悬浮 顶部 minimize pip audio island",
    },
    CatalogEntry {
        item: SettingItem::OnlineLyrics,
        tab: SettingsTab::Playback,
        title: "自动联网匹配歌词",
        keywords: "播放 歌词 lrc 自动 联网 匹配 在线 同步 缓存 音乐 lyrics online music playback",
    },
    CatalogEntry {
        item: SettingItem::Equalizer,
        tab: SettingsTab::Playback,
        title: "均衡器与预设池（作用域 / 导入）",
        keywords: "播放 均衡器 eq 预设 预设池 自定义 导入 导出 github ai 作用域 全局 播放列表 单曲 单文件 音效 低音 高音 人声 频段 equalizer preset import scope playback",
    },
    CatalogEntry {
        item: SettingItem::AboutOverview,
        tab: SettingsTab::About,
        title: "关于 Player Land 与版本信息",
        keywords: "关于 版本 更新 检查更新 update release version about player land github kennie zhangyuzhangyu233 仓库 开源 repo 作者 开发者 主页 架构 平台 渲染 内核 数据目录 rust rune d3d12 d3d11",
    },
    CatalogEntry {
        item: SettingItem::AboutCredits,
        tab: SettingsTab::About,
        title: "开源组件与技术鸣谢",
        keywords: "关于 开源 许可 协议 鸣谢 致谢 第三方 rune libmpv mpv ffmpeg lrclib autoeq equalizerapo open source credits license",
    },
    CatalogEntry {
        item: SettingItem::BackgroundPlayback,
        tab: SettingsTab::Island,
        title: "后台播放与常驻播放岛",
        keywords: "播放岛 后台播放 后台 常驻 播放岛 迷你岛 退出继续播放 background playback mini island",
    },
    CatalogEntry {
        item: SettingItem::PinSearchActions,
        tab: SettingsTab::Appearance,
        title: "首页搜索框固定图标",
        keywords: "外观 首页 搜索框 固定 快捷 图标 四大金刚 最近播放 播放列表 新建 打开 pin search actions toolbar appearance",
    },
    CatalogEntry {
        item: SettingItem::LyricMotion,
        tab: SettingsTab::Island,
        title: "音乐岛歌词动效",
        keywords: "播放岛 灵动岛 音乐岛 歌词 动效 动画 整行翻涌 逐字轮转 滚轮 翻牌 波浪 token monitor lyric motion reel roll island",
    },
    CatalogEntry {
        item: SettingItem::VoiceInput,
        tab: SettingsTab::Experimental,
        title: "语音听写",
        keywords: "实验性 语音 语音输入 听写 麦克风 离线 windows deepseek ai api gemini google whisper asr groq openai 硅基流动 本地 模块 下载 卸载 voice dictation speech experimental labs",
    },
];

pub(super) struct TabSection {
    pub(super) title: Option<&'static str>,
    pub(super) items: &'static [SettingItem],
    /// When `true`, items render their own standalone cards (used by Help & About sections).
    pub(super) standalone: bool,
}

const APPEARANCE_SECTIONS: [TabSection; 2] = [
    TabSection {
        title: None,
        items: &[SettingItem::Scheme, SettingItem::Accent, SettingItem::TextScale],
        standalone: false,
    },
    TabSection {
        title: Some("材质、动效与首页"),
        items: &[
            SettingItem::Glass,
            SettingItem::Motion,
            SettingItem::PinSearchActions,
        ],
        standalone: false,
    },
];

const ISLAND_SECTIONS: [TabSection; 2] = [
    TabSection {
        title: None,
        items: &[SettingItem::Delay, SettingItem::LyricMotion],
        standalone: false,
    },
    TabSection {
        title: Some("展开与唤醒"),
        items: &[
            SettingItem::VolumeCompact,
            SettingItem::VolumePercent,
            SettingItem::StartExpanded,
            SettingItem::QuietKeys,
            SettingItem::MinimizeToMini,
            SettingItem::BackgroundPlayback,
        ],
        standalone: false,
    },
];

const PLAYBACK_SECTIONS: [TabSection; 3] = [
    TabSection {
        title: None,
        items: &[
            SettingItem::PlayOrder,
            SettingItem::JumpSecs,
            SettingItem::VolumeStep,
        ],
        standalone: false,
    },
    TabSection {
        title: Some("音效与均衡器"),
        items: &[SettingItem::Equalizer],
        standalone: false,
    },
    TabSection {
        title: Some("播放体验"),
        items: &[
            SettingItem::WheelVolume,
            SettingItem::RememberPosition,
            SettingItem::OnlineLyrics,
        ],
        standalone: false,
    },
];

const LIBRARY_SECTIONS: [TabSection; 2] = [
    TabSection {
        title: None,
        items: &[SettingItem::LinkFolder, SettingItem::ClearRecent],
        standalone: false,
    },
    TabSection {
        title: Some("配置与重置"),
        items: &[SettingItem::ResetSettings],
        standalone: false,
    },
];

const EXPERIMENTAL_SECTIONS: [TabSection; 1] = [TabSection {
    title: Some("按需实验性模块"),
    items: &[SettingItem::VoiceInput],
    standalone: true,
}];

const HELP_SECTIONS: [TabSection; 1] = [TabSection {
    title: None,
    items: &[
        SettingItem::HelpPlaybackKeys,
        SettingItem::HelpWindowKeys,
        SettingItem::HelpTips,
    ],
    standalone: true,
}];

const ABOUT_SECTIONS: [TabSection; 1] = [TabSection {
    title: None,
    items: &[SettingItem::AboutOverview, SettingItem::AboutCredits],
    standalone: true,
}];

pub(super) fn sections_for(tab: SettingsTab) -> &'static [TabSection] {
    match tab {
        SettingsTab::Appearance => &APPEARANCE_SECTIONS,
        SettingsTab::Island => &ISLAND_SECTIONS,
        SettingsTab::Playback => &PLAYBACK_SECTIONS,
        SettingsTab::Library => &LIBRARY_SECTIONS,
        SettingsTab::Experimental => &EXPERIMENTAL_SECTIONS,
        SettingsTab::Help => &HELP_SECTIONS,
        SettingsTab::About => &ABOUT_SECTIONS,
    }
}

pub(super) fn search_matches(query: &str, experimental_mode: bool) -> Vec<usize> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    INDEX
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            if !experimental_mode && entry.tab == SettingsTab::Experimental {
                return None;
            }
            let haystack = entry.keywords.to_lowercase();
            tokens.iter().all(|tok| haystack.contains(tok)).then_some(idx)
        })
        .collect()
}

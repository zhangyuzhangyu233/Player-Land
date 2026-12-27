use super::super::*;
use super::catalog::{self, INDEX, SettingItem, TABS};
use super::controls::{
    about_info_card, action_row, choice_row, dropdown_row, glass_tuning_section, pinned_actions_row,
    rgb_section, section_title, setting_group, shortcut_card, toggle_row,
};
use crate::{
    SettingsTab,
    settings::{PlayOrder, Settings, TextScale},
};
use rune::ColorScheme;

fn about_overview_section(s: &Player, width: f32, wide: bool, theme: Theme) -> El {
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let inner_w = width - 32.;
    let logo_w = if wide && inner_w >= 410. { 78. } else { 64. };
    let logo = super::super::home::brand_logo(logo_w);

    let version_badge = el()
        .key("about-version-trigger")
        .role("button")
        .label(format!("软件版本 {version}"))
        .focusable(true)
        .focus_ring(1.5, 1., accent)
        .px(8.)
        .h((22. * ls.clamp(0.95, 1.1)).round())
        .center()
        .radius(6.)
        .cursor(Cursor::Pointer)
        .fill(accent.alpha(if theme.light { 0.11 } else { 0.16 }))
        .hover(accent.alpha(if theme.light { 0.18 } else { 0.24 }))
        .press_scale(0.95)
        .on_press(|s: &mut Player, tx: &mut Tx| {
            s.tap_about_version(tx);
        })
        .child(styled_text(version.clone(), theme.ty_caption_num()).color(accent));

    let mut title_row = row()
        .gap(9.)
        .center_y()
        .child(styled_text("Player Land", theme.ty_heading()).color(theme.fg))
        .child(version_badge);
    if s.settings.experimental_mode {
        let rc_color = tokens::semantic_amber(theme.light);
        title_row = title_row.child(
            el().px(7.)
                .h((tokens::CTRL_XS * ls.clamp(0.95, 1.1)).round())
                .center()
                .radius(6.)
                .fill(rc_color.alpha(if theme.light { 0.12 } else { 0.18 }))
                .child(styled_text("RC 通道", theme.ty_caption()).color(rc_color)),
        );
    }

    let hero_info = col()
        .w((inner_w - logo_w - 14.).max(160.))
        .gap(6.)
        .child(title_row)
        .child(styled_text("本地视频与音乐播放器", theme.ty_sub()).color(theme.fg.alpha(0.64)));

    let hero_card = if inner_w >= 292. {
        setting_group(width).px(16.).py(16.).child(
            row()
                .w(inner_w)
                .gap(14.)
                .center_y()
                .child(logo)
                .child(hero_info),
        )
    } else {
        setting_group(width).px(16.).py(16.).child(
            col()
                .w(inner_w)
                .gap(10.)
                .child(logo)
                .child(hero_info),
        )
    };

    let os_label = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let arch_label = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    };
    let data_dir = if cfg!(windows) {
        "%LOCALAPPDATA%\\KTP-Island".to_owned()
    } else {
        "~/.config/ktp-island".to_owned()
    };

    let env_rows = [
        (
            "软件版本",
            if s.settings.experimental_mode {
                format!("{version} · 实验性与 RC 候选通道")
            } else {
                format!("{version} · 正式版通道")
            },
        ),
        ("运行平台", format!("{os_label} {arch_label} · Native Rust")),
        ("界面与渲染", "Rune UI · Direct3D 12 / Direct3D 11 共享纹理".into()),
        ("解码与音效内核", "ktp-core · libmpv + FFmpeg libavfilter".into()),
        ("配置与缓存目录", data_dir),
    ];

    let (update_desc, update_btn, update_disabled) = match &s.updater.status {
        crate::updater::UpdateStatus::Idle => (
            if s.settings.experimental_mode {
                "已订阅候选发布通道（包含 RC 预发布版本）".to_owned()
            } else {
                "检查并获取最新正式版本".to_owned()
            },
            "检查更新",
            false,
        ),
        crate::updater::UpdateStatus::Checking => {
            ("正在从 GitHub 检查最新版本…".to_owned(), "检查中…", true)
        }
        crate::updater::UpdateStatus::UpToDate => {
            (format!("当前已是最新版本（{version}）"), "重新检查", false)
        }
        crate::updater::UpdateStatus::Available(rel) => (
            if rel.is_patch {
                format!("发现 {} 补丁更新 · 点击展开顶部更新岛查看详情", rel.tag)
            } else if rel.is_prerelease {
                format!("发现候选版 {} · 点击展开顶部更新岛查看详情", rel.tag)
            } else {
                format!("发现新版本 {} · 点击展开顶部更新岛查看详情", rel.tag)
            },
            "查看更新",
            false,
        ),
        crate::updater::UpdateStatus::Failed(err) => (err.clone(), "重试检查", false),
    };

    let env_card = about_info_card(width, &env_rows, theme)
        .child(action_row(
            theme,
            width,
            "about-check-update",
            "检查更新",
            &update_desc,
            update_btn,
            update_disabled,
            true,
            |s, tx| {
                s.check_for_updates(true, tx);
            },
        ))
        .child(action_row(
            theme,
            width,
            "about-open-repo",
            "开源仓库",
            crate::updater::REPO_URL,
            "打开仓库",
            false,
            true,
            |s, tx| {
                crate::updater::open_external_url(crate::updater::REPO_URL);
                s.message("正在浏览器中打开 Player Land 仓库", tx);
                tx.animated();
            },
        ))
        .child(action_row(
            theme,
            width,
            "about-open-github",
            "开发者与 GitHub 主页",
            &format!("Kennie · {}", crate::updater::AUTHOR_GITHUB_URL),
            "访问 GitHub",
            false,
            true,
            |s, tx| {
                crate::updater::open_external_url(crate::updater::AUTHOR_GITHUB_URL);
                s.message("正在浏览器中打开 GitHub 主页", tx);
                tx.animated();
            },
        ));

    col()
        .w(width)
        .gap(8.)
        .child(hero_card)
        .child(section_title(width, "应用与运行环境", theme))
        .child(env_card)
}

fn about_credits_section(width: f32, theme: Theme) -> El {
    let credits = [
        ("Rune", "原生跨平台 GPU 界面框架 (anomalyco/rune)".into()),
        ("libmpv / mpv", "音视频解封装、硬件解码、字幕渲染与时间轴内核".into()),
        ("FFmpeg libavfilter", "10 段双二阶均衡器与自动防破音前级音频管线".into()),
        ("LRCLIB", "开放社区同步歌词检索与本地缓存数据源".into()),
        ("AutoEQ / EqualizerAPO", "兼容社区与 AI 生成的均衡器预设导入格式".into()),
    ];
    col()
        .w(width)
        .gap(6.)
        .child(section_title(width, "开源组件与技术鸣谢", theme))
        .child(about_info_card(width, &credits, theme))
        .child(
            row()
                .w(width)
                .px(4.)
                .pt(2.)
                .justify_between()
                .center_y()
                .child(
                    styled_text("Player Land · Made by Kennie", theme.ty_caption())
                        .color(theme.fg.alpha(0.46)),
                )
                .child(
                    styled_text("第三方许可声明随附于 Notices 目录", theme.ty_caption())
                        .color(theme.fg.alpha(0.42)),
                ),
        )
}

pub(super) fn render_item(
    item: SettingItem,
    s: &Player,
    width: f32,
    wide: bool,
    theme: Theme,
    divider: bool,
) -> El {
    let p = s.settings;
    match item {
        SettingItem::Scheme => choice_row(
            s,
            theme,
            width,
            wide,
            "窗口主题",
            "浅色、深色或跟随系统",
            248.,
            "scheme",
            HoverGroup::SettingsScheme,
            "scheme-hover",
            "scheme-active",
            [
                ("跟随系统", Settings { scheme: ColorScheme::System, ..p }),
                ("浅色", Settings { scheme: ColorScheme::Light, ..p }),
                ("深色", Settings { scheme: ColorScheme::Dark, ..p }),
            ],
            divider,
        ),
        SettingItem::Accent => {
            let mut block = col().w(width).child(choice_row(
                s,
                theme,
                width,
                wide,
                "强调色",
                "随画面取色或固定配色",
                276.,
                "accent",
                HoverGroup::SettingsAccent,
                "accent-hover",
                "accent-active",
                [
                    ("跟随画面", Settings { accent: Accent::Video, ..p }),
                    ("系统", Settings { accent: Accent::System, ..p }),
                    ("薄荷", Settings { accent: Accent::Mint, ..p }),
                    ("自定义", Settings { accent: Accent::Custom, ..p }),
                ],
                divider,
            ));
            if p.accent == Accent::Custom {
                block = block.child(rgb_section(p, theme, width));
            }
            block
        }
        SettingItem::Glass => {
            let mut block = col().w(width).child(toggle_row(
                theme,
                width,
                "glass",
                "透明材质",
                "为窗口、播放岛和浮层启用液态玻璃材质",
                p.glass,
                Settings { glass: !p.glass, ..p },
                divider,
            ));
            if p.glass {
                block = block.child(glass_tuning_section(s, theme, width));
            }
            block
        }
        SettingItem::Motion => toggle_row(
            theme,
            width,
            "motion",
            "界面动效",
            "启用音乐流光、播放岛和页面切换动画",
            p.motion,
            Settings { motion: !p.motion, ..p },
            divider,
        ),
        SettingItem::PinSearchActions => pinned_actions_row(theme, width, p, divider),
        SettingItem::TextScale => dropdown_row(
            s,
            theme,
            width,
            "text-scale",
            "界面字号",
            "按比例调整全界面字体与行高",
            [
                (
                    TextScale::Compact.label(),
                    Settings { text_scale: TextScale::Compact, ..p },
                ),
                (
                    TextScale::Standard.label(),
                    Settings { text_scale: TextScale::Standard, ..p },
                ),
                (
                    TextScale::Comfortable.label(),
                    Settings { text_scale: TextScale::Comfortable, ..p },
                ),
                (
                    TextScale::Large.label(),
                    Settings { text_scale: TextScale::Large, ..p },
                ),
            ],
            divider,
        ),
        SettingItem::Delay => dropdown_row(
            s,
            theme,
            width,
            "delay",
            "播放时自动隐藏",
            "指针静止后收起控制栏",
            [
                ("1.5 秒", Settings { delay_ms: 1500, ..p }),
                ("2.4 秒", Settings { delay_ms: 2400, ..p }),
                ("4 秒", Settings { delay_ms: 4000, ..p }),
                ("6 秒", Settings { delay_ms: 6000, ..p }),
            ],
            divider,
        ),
        SettingItem::VolumeCompact => toggle_row(
            theme,
            width,
            "volume-compact",
            "音量栏自动收起",
            "靠近音量图标或调节音量时展开",
            p.volume_compact,
            Settings { volume_compact: !p.volume_compact, ..p },
            divider,
        ),
        SettingItem::VolumePercent => toggle_row(
            theme,
            width,
            "volume-percent",
            "展开态显示音量百分比",
            "关闭后仅在调节音量时显示百分比",
            p.volume_percent,
            Settings { volume_percent: !p.volume_percent, ..p },
            divider,
        ),
        SettingItem::StartExpanded => toggle_row(
            theme,
            width,
            "start-expanded",
            "开播默认展开控制栏",
            "关闭后仅显示文件名和已播时长",
            p.start_expanded,
            Settings { start_expanded: !p.start_expanded, ..p },
            divider,
        ),
        SettingItem::QuietKeys => toggle_row(
            theme,
            width,
            "quiet-keys",
            "静默快捷键唤醒",
            "快捷键和滚轮只唤醒播放岛，保持标题栏隐藏",
            p.quiet_keys,
            Settings { quiet_keys: !p.quiet_keys, ..p },
            divider,
        ),
        SettingItem::MinimizeToMini => toggle_row(
            theme,
            width,
            "minimize-to-mini",
            "最小化按钮转为悬浮播放",
            "播放时点击最小化，视频转画中画、音频转灵动音乐岛",
            p.minimize_to_mini,
            Settings { minimize_to_mini: !p.minimize_to_mini, ..p },
            divider,
        ),
        SettingItem::LyricMotion => dropdown_row(
            s,
            theme,
            width,
            "lyric-motion",
            "音乐岛歌词动效",
            "切换桌面音乐岛歌词的翻入方式（整行翻涌 / 逐字轮转）",
            [
                (
                    crate::settings::LyricMotion::LineRoll.label(),
                    Settings { lyric_motion: crate::settings::LyricMotion::LineRoll, ..p },
                ),
                (
                    crate::settings::LyricMotion::GlyphReel.label(),
                    Settings { lyric_motion: crate::settings::LyricMotion::GlyphReel, ..p },
                ),
            ],
            divider,
        ),
        SettingItem::OnlineLyrics => toggle_row(
            theme,
            width,
            "online-lyrics",
            "自动联网匹配歌词",
            "本地无歌词时自动在线搜索同步歌词并本地缓存",
            p.online_lyrics,
            Settings { online_lyrics: !p.online_lyrics, ..p },
            divider,
        ),
        SettingItem::PlayOrder => dropdown_row(
            s,
            theme,
            width,
            "order",
            "默认播放顺序",
            "控制列表的播放方式",
            [
                ("顺序播放", Settings { play_order: PlayOrder::Sequential, ..p }),
                ("列表循环", Settings { play_order: PlayOrder::LoopAll, ..p }),
                ("单集循环", Settings { play_order: PlayOrder::LoopOne, ..p }),
                ("随机播放", Settings { play_order: PlayOrder::Shuffle, ..p }),
            ],
            divider,
        ),
        SettingItem::JumpSecs => dropdown_row(
            s,
            theme,
            width,
            "jump",
            "快进 / 快退步长",
            "左右键与底栏按钮",
            [
                ("5 秒", Settings { jump_secs: 5, ..p }),
                ("10 秒", Settings { jump_secs: 10, ..p }),
                ("15 秒", Settings { jump_secs: 15, ..p }),
                ("30 秒", Settings { jump_secs: 30, ..p }),
            ],
            divider,
        ),
        SettingItem::VolumeStep => dropdown_row(
            s,
            theme,
            width,
            "volstep",
            "音量调节步进",
            "上下键与鼠标滚轮",
            [
                ("2%", Settings { volume_step: 2, ..p }),
                ("5%", Settings { volume_step: 5, ..p }),
                ("10%", Settings { volume_step: 10, ..p }),
            ],
            divider,
        ),
        SettingItem::WheelVolume => toggle_row(
            theme,
            width,
            "wheel-volume",
            "鼠标滚轮调节音量",
            "指针在视频画面上时生效",
            p.wheel_volume,
            Settings { wheel_volume: !p.wheel_volume, ..p },
            divider,
        ),
        SettingItem::RememberPosition => toggle_row(
            theme,
            width,
            "remember-position",
            "记录播放进度",
            "暂停或返回首页时保存播放位置和封面",
            p.remember_position,
            Settings { remember_position: !p.remember_position, ..p },
            divider,
        ),
        SettingItem::Equalizer => super::super::equalizer::settings_card(s, width, theme, divider),
        SettingItem::LinkFolder => action_row(
            theme,
            width,
            "settings-new-playlist",
            "播放列表",
            &format!(
                "已创建 {} 个列表，可添加文件夹、文件或链接",
                s.library.playlists.len()
            ),
            "新建播放列表…",
            false,
            divider,
            |s, tx| {
                s.appearance(false, tx);
                s.open_playlist_modal(tx);
            },
        ),
        SettingItem::ClearRecent => {
            let count = s.library.recent.len();
            action_row(
                theme,
                width,
                "settings-clear-recent",
                "最近播放记录",
                &format!("当前保留 {count} 条播放记录及本地封面缓存"),
                "清空记录",
                count == 0,
                divider,
                |s, tx| {
                    s.home_search = rune::TextEdit::default();
                    s.library.clear_recent();
                    s.covers.clear();
                    s.message("已清空最近播放记录", tx);
                    tx.animated();
                },
            )
        }
        SettingItem::ResetSettings => action_row(
            theme,
            width,
            "reset-settings",
            "恢复默认设置",
            "将外观、播放岛与播放偏好全部还原为初始推荐值",
            "恢复默认",
            s.settings.is_default_preferences(),
            divider,
            |s, tx| {
                s.eq_store.clear_scoped_overrides();
                let _ = s.eq_store.save();
                s.apply_settings(s.settings.reset_preferences(), tx);
                tx.animated();
            },
        ),
        SettingItem::BackgroundPlayback => toggle_row(
            theme,
            width,
            "background-playback",
            "后台播放与常驻播放岛",
            "返回首页时保持当前音视频继续播放，并在底部常驻液态玻璃迷你播放岛",
            p.background_playback,
            Settings { background_playback: !p.background_playback, ..p },
            divider,
        ),
        SettingItem::HelpPlaybackKeys => {
            let step = p.jump_secs;
            let vol_step = p.volume_step;
            let keys = [
                ("播放 / 暂停", "空格".into()),
                ("上一个 / 下一个视频", "PageUp / PageDown 或 Shift+←/→".into()),
                ("切换播放顺序（顺序 / 循环 / 随机）", "L".into()),
                ("后退 / 前进", format!("← / →（{step} 秒）")),
                ("逐帧后退 / 逐帧前进", ",  /  .".into()),
                ("A-B 区间循环", "A".into()),
                ("画面旋转 90°", "R".into()),
                ("降低 / 提高音量", format!("滚轮 / ↑ ↓（{vol_step}%）")),
                ("静音 / 取消静音", "M".into()),
                ("减速 / 加速 / 恢复 1.0×", "[  /  ]  /  \\".into()),
            ];
            col()
                .w(width)
                .gap(4.)
                .child(section_title(width, "播放与控制快捷键", theme))
                .child(shortcut_card(width, &keys, theme))
        }
        SettingItem::HelpWindowKeys => {
            let keys = [
                ("画中画播放器（置顶悬浮）", "P".into()),
                ("显示或隐藏控制栏", "单击画面".into()),
                ("切换全屏", "双击画面 / F".into()),
                ("字幕与音轨面板", "S".into()),
                ("均衡器面板", "E".into()),
                ("播放信息卡片", "I".into()),
                ("打开视频或音频", "Ctrl+O".into()),
                ("搜索当前列表或设置", "Ctrl+F".into()),
                ("切换设置分组", "Ctrl+1 ~ 7".into()),
                ("返回首页", "Ctrl+W".into()),
                ("设置 / 帮助", "F2 / F1".into()),
                ("关闭弹窗 / 退出画中画或全屏", "Esc".into()),
            ];
            col()
                .w(width)
                .gap(4.)
                .child(section_title(width, "窗口与文件快捷键", theme))
                .child(shortcut_card(width, &keys, theme))
        }
        SettingItem::HelpTips => {
            let tips = [
                "画中画模式：按 P 或点击顶栏画中画图标，窗口会自动锁定视频比例并置顶悬浮在屏幕角落，双击或按 P 即可还原。",
                "进度精调：拖拽进度条时将指针向上拉动，可进入 0.5× / 0.25× / 0.1× 精细定位。",
                "随时按 F2 可在当前画面上弹出液态玻璃设置弹窗，点击弹窗外区域或按 Esc 即可快速返回。",
                "拖放打开：支持拖入受支持的视频、音频、文件夹或外挂字幕，自动过滤压缩包等非媒体文件。",
            ];
            let mut card = setting_group(width).px(16.).py(12.).gap(7.);
            for tip in tips {
                card = card.child(styled_text(tip, theme.ty_sub()).color(theme.fg.alpha(0.68)));
            }
            col()
                .w(width)
                .gap(4.)
                .child(section_title(width, "交互技巧", theme))
                .child(card)
        }
        SettingItem::AboutOverview => about_overview_section(s, width, wide, theme),
        SettingItem::AboutCredits => about_credits_section(width, theme),
        SettingItem::VoiceInput => voice_input_section(s, width, theme),
    }
}

fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "•".repeat(chars.len().max(6));
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••••••{tail}")
}

fn voice_input_section(s: &Player, width: f32, theme: Theme) -> El {
    use crate::voice::VoiceInstallState;
    use rune::text_input;

    let accent = theme.highlight();
    let ls = theme.layout_scale();
    let inner_w = (width - 32.).max(160.);
    let p = s.settings;
    let installed = s.voice.is_installed();
    let downloading = s.voice.install.is_downloading();
    let active = p.voice_input_enabled;

    let (badge_text, badge_color) = match &s.voice.install {
        _ if !p.voice_input_enabled => ("未启用".to_owned(), theme.fg.alpha(0.62)),
        _ if matches!(s.voice.test_state, crate::voice::VoiceTestState::Failed(_)) => {
            ("检测失败".to_owned(), Color::srgb(0xd97706))
        }
        _ if !s.voice.config.use_api => ("Windows 离线".to_owned(), accent),
        VoiceInstallState::NotInstalled => ("待安装 API 模块".to_owned(), theme.fg.alpha(0.55)),
        VoiceInstallState::Downloading { downloaded, total } => {
            let label = match total {
                Some(t) if *t > 0 => {
                    let pct = ((*downloaded as f64 / *t as f64) * 100.0).round().clamp(0., 100.) as u8;
                    format!("下载中 {pct}%")
                }
                _ => "下载中…".to_owned(),
            };
            (label, accent)
        }
        VoiceInstallState::Installed { .. } if s.voice.config.is_ready() => {
            ("API 已配置".to_owned(), Color::srgb(0x10b981))
        }
        VoiceInstallState::Installed { .. } => {
            ("已启用 · 待配置 API".to_owned(), Color::srgb(0xf59e0b))
        }
        VoiceInstallState::Failed(_) => ("安装失败".to_owned(), Color::srgb(0xef4444)),
    };

    let status_pill = el()
        .key("voice-status-pill")
        .px(8.)
        .h((20. * ls.clamp(0.95, 1.08)).round())
        .center()
        .radius(10.)
        .fill(badge_color.alpha(if theme.light { 0.12 } else { 0.18 }))
        .child(styled_text(badge_text, theme.ty_caption()).color(badge_color));

    let right_ctrl_w = 46.;
    let header_text_w = (inner_w - 34. - 12. - right_ctrl_w - 12.).max(110.);

    let header_right = {
        let track_w = 46.0_f32;
        let track_h = 26.0_f32;
        let knob = 22.0_f32;
        let kx = if p.voice_input_enabled {
            track_w - knob - 2.
        } else {
            2.
        };
        let mut thumb = el()
            .key("voice-input-toggle-knob")
            .absolute(kx, 2.)
            .size(knob, knob)
            .radius(knob * 0.5)
            .fill(Color::WHITE)
            .shadow(1.5, 5., Color::BLACK.alpha(0.24));
        if theme.motion {
            thumb = thumb.frame_motion(Curve::Spring(Spring::new(0.26, 0.16)));
        }
        el()
            .key("voice-input-toggle")
            .role("switch")
            .label("启用语音输入")
            .focusable(true)
            .focus_ring(1.5, 1., accent)
            .size(track_w, track_h)
            .radius(track_h * 0.5)
            .cursor(Cursor::Pointer)
            .fill(if p.voice_input_enabled {
                accent
            } else {
                theme.fg.alpha(if theme.light { 0.16 } else { 0.22 })
            })
            .press_scale(0.95)
            .on_press(move |s: &mut Player, tx: &mut Tx| {
                s.set_voice_input_enabled(!s.settings.voice_input_enabled, tx);
            })
            .child(thumb)
    };

    let header_row = row()
        .w(width)
        .px(16.)
        .py(14.)
        .gap(12.)
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(12.)
                .center_y()
                .child(
                    el()
                        .size(34., 34.)
                        .radius(17.)
                        .center()
                        .fill(if active {
                            accent
                        } else {
                            theme.fg.alpha(if theme.light { 0.08 } else { 0.14 })
                        })
                        .child(icon(&VOICE_WAVE, 18.).color(if active {
                            if theme.light { white() } else { ink() }
                        } else {
                            theme.fg.alpha(0.78)
                        })),
                )
                .child(
                    col()
                        .w(header_text_w)
                        .gap(3.)
                        .child(
                            row()
                                .gap(8.)
                                .center_y()
                                .child(styled_text("语音听写", theme.ty_body()).color(theme.fg))
                                .child(status_pill),
                        )
                        .child(
                            styled_text(
                                "离线听写会优先识别媒体库中的歌手、歌名和视频文件名。",
                                theme.ty_sub(),
                            )
                            .color(theme.fg.alpha(0.62))
                            .w(header_text_w)
                            .wrap(),
                        ),
                ),
        )
        .child(header_right);

    let divider_color = theme.fg.alpha(if theme.light { 0.075 } else { 0.08 });
    let mut card = setting_group(width)
        .key("voice-input-card")
        .child(header_row);

    // Module lifecycle row: local import (when not installed) or version + clean uninstall (when installed).
    let lifecycle_row = if let VoiceInstallState::Installed { version } = &s.voice.install {
        let uninstall_fg = tokens::semantic_coral(theme.light);
        let btn_h = (tokens::CTRL_SM * ls).round();
        row()
            .w(width)
            .px(16.)
            .py(10.)
            .center_y()
            .justify_between()
            .child(
                styled_text(
                    if version.is_empty() { "API 模块已安装 · 卸载会清除听写配置".to_owned() }
                    else { format!("API 模块 v{version} · 卸载会清除听写配置") },
                    theme.ty_caption(),
                )
                .color(theme.fg.alpha(0.54))
                .w((inner_w - 92.).max(100.))
                .wrap(),
            )
            .child(
                button(
                    "voice-uninstall-btn",
                    "卸载语音输入模块",
                    styled_text("卸载模块", theme.ty_caption()).color(uninstall_fg),
                    |s, tx| {
                        s.uninstall_voice_module(tx);
                    },
                )
                .size(78., btn_h)
                .radius(btn_h * 0.5)
                .fill(uninstall_fg.alpha(if theme.light { 0.10 } else { 0.15 }))
                .hover(uninstall_fg.alpha(if theme.light { 0.17 } else { 0.24 }))
                .press_scale(0.96),
            )
    } else {
        let btn_h = (tokens::CTRL_SM * ls).round();
        let err_color = tokens::semantic_coral(theme.light);
        let download = if downloading {
            el()
                .key("voice-download-busy")
                .size(96., (30. * ls).round())
                .radius(15.)
                .center()
                .fill(accent.alpha(0.14))
                .child(styled_text("下载中…", theme.ty_sub_strong()).color(accent))
        } else {
            button(
                "voice-download-btn",
                "下载并安装 API 模块",
                styled_text("下载 API 模块", theme.ty_sub_strong())
                    .color(if theme.light { white() } else { ink() }),
                |s, tx| {
                    s.download_voice_module(tx);
                },
            )
            .size(96., (30. * ls).round())
            .radius(15.)
            .fill(accent)
            .hover(accent.mix(white(), 0.12))
            .press_scale(0.96)
        };

        let (hint, hint_color) = match &s.voice.install {
            VoiceInstallState::Failed(err) => (err.clone(), err_color),
            _ => (
                "离线听写已内置".to_owned(),
                theme.fg.alpha(0.54),
            ),
        };
        row()
            .w(width)
            .px(16.)
            .py(10.)
            .center_y()
            .justify_between()
            .child(
                styled_text(hint, theme.ty_caption())
                    .color(hint_color)
                    .w((inner_w - 202.).max(48.))
                    .wrap(),
            )
            .child(download)
            .child(
                button(
                    "voice-import-btn",
                    "从本地导入 player-land-voice.exe",
                    styled_text("本地导入…", theme.ty_caption()).color(theme.fg.alpha(0.84)),
                    |s, tx| {
                        s.browse_voice_module(tx);
                    },
                )
                .size(82., btn_h)
                .radius(btn_h * 0.5)
                .fill(theme.fg.alpha(if theme.light { 0.05 } else { 0.09 }))
                .border(tokens::HAIRLINE, theme.fg.alpha(if theme.light { 0.09 } else { 0.13 }))
                .hover(theme.fg.alpha(if theme.light { 0.10 } else { 0.15 }))
                .press_scale(0.96),
            )
    };
    card = card.child(super::controls::hairline(width, theme)).child(lifecycle_row);

    if active {
        let field_h = (34. * ls).round();
        let field_fill = if theme.light {
            Color::srgb(0xffffff).alpha(0.76)
        } else {
            white().alpha(0.075)
        };
        let field_border = theme.fg.alpha(if theme.light { 0.12 } else { 0.15 });

        let endpoint_box = el()
            .size(inner_w, field_h)
            .px(11.)
            .radius(9.)
            .continuous_corners()
            .fill(field_fill)
            .border(1., field_border)
            .focus_ring_for("voice-api-endpoint", 1.5, 1., accent)
            .center_y()
            .child(
                text_input(&s.settings_ui.voice_endpoint, theme.ty_sub())
                    .key("voice-api-endpoint")
                    .label("语音听写 API 地址")
                    .single_line()
                    .size((inner_w - 22.).max(80.), field_h - 6.)
                    .align_y(Align::Center)
                    .color(theme.fg)
                    .placeholder(
                        "服务地址或完整听写接口，如 https://api.deepseek.com",
                        theme.fg.alpha(0.40),
                    )
                    .caret(accent, accent.alpha(0.24))
                    .on_edit(|s: &mut Player| &mut s.settings_ui.voice_endpoint)
                    .on_input_change(|s: &mut Player, tx: &mut Tx| {
                        s.sync_voice_config_from_inputs(tx);
                    }),
            );

        let key_has_val = !s.settings_ui.voice_api_key.text.trim().is_empty();
        let show_key_input = s.settings_ui.voice_key_visible || !key_has_val;
        let toggle_w = 54.0_f32;
        let key_inner_w = (inner_w - 22. - if key_has_val { toggle_w + 8. } else { 0. }).max(80.);
        let mut key_row = row()
            .size(inner_w, field_h)
            .px(11.)
            .gap(8.)
            .radius(9.)
            .continuous_corners()
            .fill(field_fill)
            .border(1., field_border)
            .focus_ring_for("voice-api-key", 1.5, 1., accent)
            .center_y();
        if show_key_input {
            key_row = key_row.child(
                text_input(&s.settings_ui.voice_api_key, theme.ty_sub())
                    .key("voice-api-key")
                    .label("语音听写 API Key")
                    .single_line()
                    .size(key_inner_w, field_h - 6.)
                    .align_y(Align::Center)
                    .color(theme.fg)
                    .placeholder("AIza... / sk-...（本地 Whisper 服务可留空）", theme.fg.alpha(0.40))
                    .caret(accent, accent.alpha(0.24))
                    .on_focus_change(|s: &mut Player, focused, tx: &mut Tx| {
                        s.settings_ui.voice_key_visible = focused;
                        tx.instant();
                    })
                    .on_edit(|s: &mut Player| &mut s.settings_ui.voice_api_key)
                    .on_input_change(|s: &mut Player, tx: &mut Tx| {
                        s.sync_voice_config_from_inputs(tx);
                    }),
            );
        } else {
            key_row = key_row.child(
                row()
                    .key("voice-api-key-masked")
                    .size(key_inner_w, field_h - 6.)
                    .center_y()
                    .cursor(Cursor::Pointer)
                    .on_press(|s: &mut Player, tx: &mut Tx| {
                        s.settings_ui.voice_key_visible = true;
                        tx.focus_when_shown("voice-api-key", false);
                        tx.animated();
                    })
                    .child(
                        styled_text(
                            mask_api_key(&s.settings_ui.voice_api_key.text),
                            theme.ty_sub(),
                        )
                        .color(theme.fg.alpha(0.76)),
                    ),
            );
        }
        if key_has_val {
            let label = if s.settings_ui.voice_key_visible {
                "隐藏"
            } else {
                "显示"
            };
            key_row = key_row.child(
                button(
                    "voice-key-vis",
                    label,
                    styled_text(label, theme.ty_caption()).color(accent),
                    move |s, tx| {
                        s.settings_ui.voice_key_visible = label == "显示";
                        tx.animated();
                    },
                )
                .size(toggle_w, 22.)
                .radius(11.)
                .fill(accent.alpha(if theme.light { 0.11 } else { 0.18 }))
                .hover(accent.alpha(if theme.light { 0.18 } else { 0.26 })),
            );
        }

        let model_box = el()
            .size(inner_w, field_h)
            .px(11.)
            .radius(9.)
            .continuous_corners()
            .fill(field_fill)
            .border(1., field_border)
            .focus_ring_for("voice-api-model", 1.5, 1., accent)
            .center_y()
            .child(
                text_input(&s.settings_ui.voice_model, theme.ty_sub())
                    .key("voice-api-model")
                    .label("语音听写模型")
                    .single_line()
                    .size((inner_w - 22.).max(80.), field_h - 6.)
                    .align_y(Align::Center)
                    .color(theme.fg)
                    .placeholder(
                        "gemini-2.5-flash / whisper-1 / FunAudioLLM/SenseVoiceSmall",
                        theme.fg.alpha(0.40),
                    )
                    .caret(accent, accent.alpha(0.24))
                    .on_edit(|s: &mut Player| &mut s.settings_ui.voice_model)
                    .on_input_change(|s: &mut Player, tx: &mut Tx| {
                        s.sync_voice_config_from_inputs(tx);
                    }),
            );

        let use_api = s.voice.config.use_api;
        let ready = s.voice.config.is_ready() && (!use_api || installed);
        let testing = matches!(s.voice.test_state, crate::voice::VoiceTestState::Testing);
        let err_color = Color::srgb(if theme.light { 0xb43222 } else { 0xffa698 });
        let (status_text, hint_color, test_error_detail) = match &s.voice.test_state {
            crate::voice::VoiceTestState::Testing => {
                ("正在检查听写服务…".to_owned(), accent, None)
            }
            crate::voice::VoiceTestState::Ok { latency_ms } => (
                format!("检测通过 · {latency_ms} ms"),
                Color::srgb(0x10b981),
                None,
            ),
            crate::voice::VoiceTestState::Failed(err) => (
                "检测未通过".to_owned(),
                err_color,
                Some(err.as_str()),
            ),
            crate::voice::VoiceTestState::Idle => (
                if use_api && !installed { "使用自定义接口前请先安装 API 模块".to_owned() }
                else { s.voice.config.status_hint().to_owned() },
                if ready {
                    Color::srgb(0x10b981)
                } else {
                    Color::srgb(0xd97706)
                },
                None,
            ),
        };
        let test_btn_w = 78.0_f32;
        let test_btn_h = (26. * ls.clamp(0.95, 1.08)).round();
        let test_btn_label = if testing { "测试中…" } else if use_api { "测试连接" } else { "检测引擎" };
        let test_disabled = !ready || testing;
        let test_btn = if test_disabled {
            el()
                .key("voice-test-btn")
                .size(test_btn_w, test_btn_h)
                .radius(test_btn_h * 0.5)
                .center()
                .fill(theme.fg.alpha(0.05))
                .border(1., theme.fg.alpha(0.08))
                .child(styled_text(test_btn_label, theme.ty_caption()).color(if testing {
                    accent
                } else {
                    theme.fg.alpha(0.38)
                }))
        } else {
            button(
                "voice-test-btn",
                "检查所选的语音听写服务",
                styled_text(test_btn_label, theme.ty_caption()).color(accent),
                |s, tx| {
                    s.test_voice_connection(tx);
                },
            )
            .size(test_btn_w, test_btn_h)
            .radius(test_btn_h * 0.5)
            .fill(accent.alpha(if theme.light { 0.11 } else { 0.18 }))
            .border(1., accent.alpha(if theme.light { 0.24 } else { 0.30 }))
            .hover(accent.alpha(if theme.light { 0.18 } else { 0.26 }))
            .press_scale(0.96)
        };
        let status_w = (inner_w - test_btn_w - 12.).max(100.);
        let status_row = row()
            .w(inner_w)
            .gap(12.)
            .center_y()
            .justify_between()
            .child(
                styled_text(status_text, theme.ty_caption())
                    .color(hint_color)
                    .w(status_w)
                    .wrap(),
            )
            .child(test_btn);

        let mut modes = row().w(inner_w).gap(6.).center_y();
        for (id, label, api) in [
            ("voice-local-mode", "Windows 离线", false),
            ("voice-api-mode", "自定义 API", true),
        ] {
            let selected = api == use_api;
            let option = button(
                id, label,
                styled_text(label, theme.ty_sub_strong()).color(if selected { accent } else { theme.fg.alpha(0.70) }),
                move |s, tx| {
                    if s.voice.config.use_api != api {
                        s.voice.config.use_api = api;
                        if api {
                            s.voice.shutdown_offline();
                        } else {
                            s.voice.warmup_offline();
                        }
                        s.settings_ui.sync_voice_inputs(&s.voice.config);
                        s.voice.clear_test_state();
                        s.voice.save_config();
                        tx.instant();
                    }
                },
            )
            .size((inner_w - 6.) * 0.5, field_h)
            .radius(9.)
            .fill(if selected { accent.alpha(0.14) } else { theme.fg.alpha(0.045) })
            .hover(accent.alpha(0.10));
            modes = modes.child(option);
        }

        let mut api_panel = col()
            .key("voice-api-config-panel")
            .w(width)
            .px(16.)
            .py(12.)
            .gap(8.)
            .child(modes);
        if use_api {
            let field = |label: &'static str, input: El| {
                col().w(inner_w).gap(4.)
                    .child(styled_text(label, theme.ty_caption()).color(theme.fg.alpha(0.60)))
                    .child(input)
            };
            api_panel = api_panel
                .child(field("API 地址", endpoint_box))
                .child(field("API Key", key_row));
            if s.voice.config.is_deepseek() {
                api_panel = api_panel.child(
                    styled_text("DeepSeek 语音识别 · /v1/tools/asr · 说完后提交一次，无需模型名", theme.ty_caption())
                        .key("voice-deepseek-hint")
                        .color(theme.fg.alpha(0.76)).w(inner_w).wrap(),
                );
            } else {
                api_panel = api_panel.child(field("听写模型", model_box));
            }
        }
        api_panel = api_panel.child(status_row);
        if let Some(detail) = test_error_detail.or(s.voice.last_error.as_deref()) {
            let box_w = inner_w;
            let text_w = (box_w - 20.).max(100.);
            api_panel = api_panel.child(
                el()
                    .key("voice-api-error-box")
                    .w(box_w)
                    .px(10.)
                    .py(8.)
                    .radius(9.)
                    .continuous_corners()
                    .fill(err_color.alpha(if theme.light { 0.08 } else { 0.14 }))
                    .border(1., err_color.alpha(if theme.light { 0.18 } else { 0.24 }))
                    .child(
                        styled_text(detail, theme.ty_caption())
                            .color(err_color)
                            .w(text_w)
                            .wrap(),
                    ),
            );
        }
        let mic_row = el()
            .w(width)
            .px(16.)
            .py(11.)
            .border_sides([1., 0., 0., 0.], divider_color)
            .child(super::controls::voice_mic_dropdown_block(s, theme, inner_w));
        card = card.child(api_panel).child(mic_row);
    }

    card
}

pub(super) fn page_tab(tab: SettingsTab, s: &Player, width: f32, wide: bool, theme: Theme) -> El {
    let sections = catalog::sections_for(tab);
    let mut out = match tab {
        SettingsTab::Help => col().key("key-guide").w(width).gap(12.),
        SettingsTab::About => col().key("about-page").w(width).gap(12.),
        SettingsTab::Experimental => {
            let accent = theme.highlight();
            let exit_fg = Color::srgb(if theme.light { 0xc62828 } else { 0xff8a80 });
            let repo_w = 72.0_f32;
            let exit_w = 96.0_f32;
            let text_w = (width - 32. - 28. - 10. - repo_w - exit_w - 18.).max(100.);
            let banner = setting_group(width)
                .key("experimental-banner")
                .px(16.)
                .py(12.)
                .child(
                    row()
                        .w(width - 32.)
                        .gap(10.)
                        .center_y()
                        .justify_between()
                        .child(
                            row()
                                .gap(10.)
                                .center_y()
                                .child(
                                    el().size(28., 28.)
                                        .radius(8.)
                                        .continuous_corners()
                                        .center()
                                        .fill(accent.alpha(if theme.light { 0.12 } else { 0.20 }))
                                        .child(icon(&FLASK, 15.).color(accent)),
                                )
                                .child(
                                    col()
                                        .w(text_w)
                                        .gap(2.)
                                        .child(
                                            styled_text("前沿实验室 · RC 预发布通道", theme.ty_body())
                                                .color(theme.fg)
                                                .w(text_w)
                                                .wrap(),
                                        )
                                        .child(
                                            styled_text(
                                                "已开启实验性功能与候选版本（RC）更新通道，可随时一键退出并恢复正式版通道。",
                                                theme.ty_caption(),
                                            )
                                            .color(theme.fg.alpha(0.60))
                                            .w(text_w)
                                            .wrap(),
                                        ),
                                ),
                        )
                        .child(
                            row()
                                .gap(6.)
                                .center_y()
                                .child(
                                    button(
                                        "experimental-open-repo",
                                        "查看 experimental 仓库目录",
                                        styled_text("仓库目录", theme.ty_caption()).color(accent),
                                        |s, tx| {
                                            crate::updater::open_external_url(
                                                crate::voice::MODULE_REPO_URL,
                                            );
                                            s.message("正在浏览器中打开 experimental 模块目录", tx);
                                            tx.animated();
                                        },
                                    )
                                    .size(repo_w, 26.)
                                    .radius(13.)
                                    .fill(accent.alpha(if theme.light { 0.10 } else { 0.16 }))
                                    .hover(accent.alpha(if theme.light { 0.17 } else { 0.24 })),
                                )
                                .child(
                                    button(
                                        "exp-exit-btn",
                                        "退出实验性模式并恢复正式版通道",
                                        styled_text("退出实验性", theme.ty_caption()).color(exit_fg),
                                        |s, tx| {
                                            s.disable_experimental_mode(tx);
                                        },
                                    )
                                    .size(exit_w, 26.)
                                    .radius(13.)
                                    .fill(exit_fg.alpha(if theme.light { 0.10 } else { 0.15 }))
                                    .hover(exit_fg.alpha(if theme.light { 0.17 } else { 0.24 }))
                                    .press_scale(0.96),
                                ),
                        ),
                );
            col().key("experimental-page").w(width).gap(10.).child(banner)
        }
        _ => col().w(width).gap(8.),
    };
    for sec in sections {
        if let Some(title) = sec.title {
            out = out.child(section_title(width, title, theme));
        }
        if sec.standalone {
            for &it in sec.items {
                out = out.child(render_item(it, s, width, wide, theme, false));
            }
        } else {
            let mut card = setting_group(width);
            for (idx, &it) in sec.items.iter().enumerate() {
                card = card.child(render_item(it, s, width, wide, theme, idx > 0));
            }
            out = out.child(card);
        }
    }
    out
}

pub(super) fn page_search(
    query: &str,
    matched_indices: &[usize],
    focused: Option<usize>,
    s: &Player,
    width: f32,
    wide: bool,
    theme: Theme,
) -> El {
    let btn_h = (30. * theme.layout_scale()).round();
    if matched_indices.is_empty() {
        let clear_style = theme.ty_sub_strong();
        let clear_w = (rune::text::advance("清空搜索", clear_style).ceil() + 26.).max(86.);
        return setting_group(width)
            .key("search-empty")
            .px(20.)
            .py(28.)
            .center()
            .gap(10.)
            .child(
                styled_text(format!("未找到与“{query}”相关的设置"), theme.ty_body_regular())
                    .color(theme.fg.alpha(0.64))
                    .max_w(width - 40.)
                    .truncate_middle(),
            )
            .child(
                button(
                    "clear-search-empty",
                    "清空搜索",
                    styled_text("清空搜索", clear_style).color(theme.highlight()),
                    |s, tx| {
                        s.clear_settings_search();
                        tx.animated();
                    },
                )
                .size(clear_w, btn_h)
                .radius(8.)
                .fill(theme.highlight().alpha(0.11))
                .hover(theme.highlight().alpha(0.17)),
            );
    }

    if let Some(focus_idx) = focused {
        let entry = &INDEX[focus_idx];
        let tab_title = catalog::tab_meta(entry.tab).title;
        let focus_el = if matches!(entry.tab, SettingsTab::Help | SettingsTab::About) {
            render_item(entry.item, s, width, wide, theme, false)
        } else {
            setting_group(width)
                .radius(tokens::RADIUS_LG)
                .continuous_corners()
                .clip_rounded(tokens::RADIUS_LG)
                .fill(theme.highlight().alpha(if theme.light { 0.05 } else { 0.08 }))
                .border(tokens::HAIRLINE, theme.highlight().alpha(0.45))
                .child(render_item(entry.item, s, width, wide, theme, false))
        };
        let all_style = theme.ty_sub();
        let all_w = (rune::text::advance("显示全部匹配项", all_style).ceil() + 24.).max(112.);
        let open_label = format!("查看“{tab_title}”全部设置");
        let open_style = theme.ty_sub_strong();
        let open_w = (rune::text::advance(&open_label, open_style).ceil() + 24.).clamp(112., 228.);
        return col()
            .key(format!("search-focus-{focus_idx}"))
            .w(width)
            .gap(12.)
            .child(focus_el)
            .child(
                row()
                    .w(width)
                    .gap(8.)
                    .center_y()
                    .child(
                        button(
                            "show-all-search-results",
                            "显示全部匹配项",
                            styled_text("显示全部匹配项", all_style).color(theme.fg.alpha(0.76)),
                            |s, tx| {
                                s.settings_ui.clear_focus();
                                s.hover.clear();
                                tx.animated();
                            },
                        )
                        .size(all_w, btn_h)
                        .radius(8.)
                        .fill(theme.fg.alpha(if theme.light { 0.05 } else { 0.075 }))
                        .hover(theme.fg.alpha(if theme.light { 0.085 } else { 0.12 })),
                    )
                    .child(
                        button(
                            "open-focused-tab",
                            &open_label,
                            styled_text(open_label.clone(), open_style).color(theme.highlight()),
                            move |s, tx| {
                                s.settings_ui.select_tab(entry.tab);
                                s.hover.clear();
                                tx.animated();
                            },
                        )
                        .size(open_w, btn_h)
                        .radius(8.)
                        .fill(theme.highlight().alpha(0.11))
                        .hover(theme.highlight().alpha(0.17)),
                    ),
            );
    }

    let mut out = col().key("search-results").w(width).gap(12.);
    for meta in &TABS {
        let items: Vec<SettingItem> = matched_indices
            .iter()
            .filter_map(|&idx| {
                let entry = &INDEX[idx];
                (entry.tab == meta.tab).then_some(entry.item)
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        if matches!(meta.tab, SettingsTab::Help | SettingsTab::About) {
            for it in items {
                out = out.child(render_item(it, s, width, wide, theme, false));
            }
        } else {
            let mut card = setting_group(width);
            for (idx, it) in items.into_iter().enumerate() {
                card = card.child(render_item(it, s, width, wide, theme, idx > 0));
            }
            out = out
                .child(section_title(width, meta.title, theme))
                .child(card);
        }
    }
    out
}

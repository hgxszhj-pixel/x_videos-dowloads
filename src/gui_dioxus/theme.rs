//! 主题配置
//!
//! 阶段 2 之后这里的职责只剩一件事：把「当前主题」翻译成 CSS 变量。
//! 具体颜色全部住在 `assets/app.css`（`var(--bg)` / `var(--accent)` …），
//! 各屏只写 class，不再从 Rust 拼样式字符串。

/// 主题配置
#[derive(Default, Clone, PartialEq)]
pub(super) enum AppTheme {
    #[default]
    Purple, // 紫色渐变
    Ocean,  // 海洋蓝
    Sunset, // 日落橙
    Forest, // 森林绿
}

impl AppTheme {
    /// 主题渐变（强调色到副色的 135° 线性渐变）。
    pub(super) fn gradient(&self) -> &'static str {
        match self {
            AppTheme::Purple => "linear-gradient(135deg, #667eea 0%, #764ba2 100%)",
            AppTheme::Ocean => "linear-gradient(135deg, #0066ff 0%, #00d4ff 100%)",
            AppTheme::Sunset => "linear-gradient(135deg, #ff6b6b 0%, #ffa502 100%)",
            AppTheme::Forest => "linear-gradient(135deg, #11998e 0%, #38ef7d 100%)",
        }
    }

    /// 主题的四条 CSS 变量（`--bg / --card-bg / --gradient / --accent`）。
    ///
    /// 写成内联 style 而不是切 class：实测 Dioxus 0.7.9 桌面端对根节点**属性**
    /// （`class` / `data-theme`）只在首帧求值，换主题时 DOM 不刷新，界面会卡在
    /// 首帧主题（2026-11-09 踩过，排查了两小时）。内联 style 一直能正确 patch
    /// —— 进度条宽度就靠它。
    pub(super) fn css_vars(&self) -> String {
        let (bg, card) = match self {
            AppTheme::Purple => ("#1a1a2e", "rgba(102, 126, 234, 0.15)"),
            AppTheme::Ocean => ("#0a192f", "rgba(0, 102, 255, 0.15)"),
            AppTheme::Sunset => ("#2d1f1f", "rgba(255, 107, 107, 0.15)"),
            AppTheme::Forest => ("#0d261f", "rgba(17, 153, 142, 0.15)"),
        };
        format!(
            "--bg: {bg}; --card-bg: {card}; --gradient: {}; --accent: {};",
            self.gradient(),
            self.accent_hex()
        )
    }

    /// 强调色（各主题 gradient 的起始 hex）
    fn accent_hex(&self) -> &'static str {
        match self {
            AppTheme::Purple => "#667eea",
            AppTheme::Ocean => "#0066ff",
            AppTheme::Sunset => "#ff6b6b",
            AppTheme::Forest => "#11998e",
        }
    }

    /// CSS 类名的主题后缀 —— 与 `assets/app.css` 的 `.swatch--<name>` 一一对应。
    pub(super) fn css_name(&self) -> &'static str {
        match self {
            AppTheme::Purple => "purple",
            AppTheme::Ocean => "ocean",
            AppTheme::Sunset => "sunset",
            AppTheme::Forest => "forest",
        }
    }
}

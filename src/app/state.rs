use crate::config::{Keybinds, NewTerminalCwdConfig, SoundConfig, ToastConfig};
use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::detect::AgentState;
use crate::layout::{PaneId, PaneInfo};

pub(crate) type InstalledPluginRegistry =
    std::collections::HashMap<String, crate::api::schema::InstalledPluginInfo>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PluginPaneRecord {
    pub plugin_id: String,
    pub entrypoint: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PopupPaneState {
    pub pane_id: PaneId,
    pub terminal_id: crate::terminal::TerminalId,
    pub width: Option<crate::popup_size::PopupSize>,
    pub height: Option<crate::popup_size::PopupSize>,
}

use crate::terminal_theme::{HostAppearance, RgbColor, TerminalTheme};
use crate::workspace::Workspace;

// ---------------------------------------------------------------------------
// Theme palette — all UI colors in one place, ready for theming
// ---------------------------------------------------------------------------

/// All colors used by the UI. Derived from a base accent color for now,
/// but structured so a full theme system can replace it later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// Primary accent (highlight, active borders).
    pub accent: Color,
    /// Background for the tab bar, floating panels, overlays, and modals.
    pub panel_bg: Color,
    /// Optional desktop sidebar background. Reset preserves the terminal background.
    pub sidebar_bg: Color,
    /// Background for the active workspace and focused agent rows.
    pub active_row_bg: Color,
    /// Background for the Navigate-mode cursor row in the sidebar.
    pub selection_bg: Color,
    /// Subtle surface background for selected/focused items.
    pub surface0: Color,
    /// Slightly lighter surface for hover/active states.
    pub surface1: Color,
    /// Very dim surface for separators.
    pub surface_dim: Color,
    /// Muted text (secondary info, numbers).
    pub overlay0: Color,
    /// Slightly brighter overlay text.
    pub overlay1: Color,
    /// Main text color — soft white.
    pub text: Color,
    /// Subdued text (workspace numbers, dim labels).
    pub subtext0: Color,
    /// Branch name / special label color.
    pub mauve: Color,
    /// Done / idle states.
    pub green: Color,
    /// Working / running states.
    pub yellow: Color,
    /// Needs attention / blocked states.
    pub red: Color,
    /// Unseen / done notification accent.
    pub blue: Color,
    /// Notification accent / unseen markers.
    pub teal: Color,
    /// Interrupted / warning states.
    pub peach: Color,
}

impl Palette {
    /// Catppuccin Mocha — the default.
    #[cfg(test)]
    pub fn catppuccin() -> Self {
        Self {
            accent: Color::Rgb(137, 180, 250), // blue
            panel_bg: Color::Rgb(24, 24, 37),
            sidebar_bg: Color::Reset,
            active_row_bg: Color::Rgb(30, 30, 46),
            selection_bg: Color::Rgb(49, 50, 68),
            surface0: Color::Rgb(49, 50, 68),
            surface1: Color::Rgb(69, 71, 90),
            surface_dim: Color::Rgb(30, 30, 46),
            overlay0: Color::Rgb(108, 112, 134),
            overlay1: Color::Rgb(127, 132, 156),
            text: Color::Rgb(205, 214, 244),
            subtext0: Color::Rgb(166, 173, 200),
            mauve: Color::Rgb(203, 166, 247),
            green: Color::Rgb(166, 227, 161),
            yellow: Color::Rgb(249, 226, 175),
            red: Color::Rgb(243, 139, 168),
            blue: Color::Rgb(137, 180, 250),
            teal: Color::Rgb(148, 226, 213),
            peach: Color::Rgb(250, 179, 135),
        }
    }

    /// Catppuccin Latte — the light Catppuccin flavor.
    #[cfg(test)]
    pub fn catppuccin_latte() -> Self {
        Self {
            accent: Color::Rgb(30, 102, 245),
            panel_bg: Color::Rgb(239, 241, 245),
            sidebar_bg: Color::Reset,
            active_row_bg: Color::Rgb(230, 233, 239),
            selection_bg: Color::Rgb(189, 208, 245),
            surface0: Color::Rgb(204, 208, 218),
            surface1: Color::Rgb(188, 192, 204),
            surface_dim: Color::Rgb(230, 233, 239),
            overlay0: Color::Rgb(156, 160, 176),
            overlay1: Color::Rgb(140, 143, 161),
            text: Color::Rgb(76, 79, 105),
            subtext0: Color::Rgb(108, 111, 133),
            mauve: Color::Rgb(136, 57, 239),
            green: Color::Rgb(64, 160, 43),
            yellow: Color::Rgb(223, 142, 29),
            red: Color::Rgb(210, 15, 57),
            blue: Color::Rgb(30, 102, 245),
            teal: Color::Rgb(23, 146, 153),
            peach: Color::Rgb(254, 100, 11),
        }
    }

    /// Em todos os temas do fork (Pretorian padrão, pérola, escuro, Amethyst e Pink Diamond, Pink
    /// e ZenDataOps) os painéis usam fundo e texto próprios, independentes do terminal hospedeiro.
    /// Sem isso, foot, Windows Terminal (WSL) e qualquer terminal de outra cor mostram a barra
    /// lateral num tom e os painéis em outro.
    /// Devolve `(texto, fundo)` quando vale.
    pub fn cores_paineis_fixas(&self, theme_name: &str) -> Option<(RgbColor, RgbColor)> {
        crate::config::canonical_theme_name(theme_name)?;
        match (self.text, self.panel_bg) {
            (Color::Rgb(tr, tg, tb), Color::Rgb(fr, fg, fb)) => Some((
                RgbColor {
                    r: tr,
                    g: tg,
                    b: tb,
                },
                RgbColor {
                    r: fr,
                    g: fg,
                    b: fb,
                },
            )),
            _ => None,
        }
    }

    /// Pretorian — tema claro padrão deste fork, com os tokens de `tokens.css` do Pretorian.
    pub fn pretorian() -> Self {
        Self {
            accent: Color::Rgb(70, 76, 101),
            panel_bg: Color::Rgb(255, 255, 255),
            sidebar_bg: Color::Rgb(246, 247, 249),
            active_row_bg: Color::Rgb(241, 243, 245),
            selection_bg: Color::Rgb(224, 228, 235),
            surface0: Color::Rgb(241, 243, 245),
            surface1: Color::Rgb(224, 228, 235),
            surface_dim: Color::Rgb(246, 247, 249),
            overlay0: Color::Rgb(104, 108, 117),
            overlay1: Color::Rgb(104, 108, 117),
            text: Color::Rgb(47, 51, 68),
            subtext0: Color::Rgb(104, 108, 117),
            mauve: Color::Rgb(70, 76, 101),
            green: Color::Rgb(104, 108, 117),
            yellow: Color::Rgb(104, 108, 117),
            red: Color::Rgb(161, 81, 76),
            blue: Color::Rgb(70, 76, 101),
            teal: Color::Rgb(104, 108, 117),
            peach: Color::Rgb(104, 108, 117),
        }
    }

    /// Pretorian pérola — o claro de "ouro e madrepérola", para o terminal ao lado da tela dos
    /// trabalhos. Radix Colors, light.ts: mauve é a pedra (superfícies e texto) e gold o metal
    /// (acento); os estados usam ruby, jade e amber no passo 11, como `tokens.css` da tela.
    pub fn pretorian_perola() -> Self {
        Self {
            accent: Color::Rgb(113, 98, 75),
            panel_bg: Color::Rgb(255, 255, 255),
            sidebar_bg: Color::Rgb(250, 249, 251),
            active_row_bg: Color::Rgb(242, 239, 243),
            selection_bg: Color::Rgb(227, 223, 230),
            surface0: Color::Rgb(242, 239, 243),
            surface1: Color::Rgb(227, 223, 230),
            surface_dim: Color::Rgb(250, 249, 251),
            overlay0: Color::Rgb(132, 130, 142),
            overlay1: Color::Rgb(101, 99, 109),
            text: Color::Rgb(33, 31, 38),
            subtext0: Color::Rgb(101, 99, 109),
            mauve: Color::Rgb(113, 98, 75),
            green: Color::Rgb(32, 131, 104),
            yellow: Color::Rgb(171, 100, 0),
            red: Color::Rgb(202, 36, 77),
            blue: Color::Rgb(113, 98, 75),
            teal: Color::Rgb(101, 99, 109),
            peach: Color::Rgb(171, 100, 0),
        }
    }

    /// Pretorian escuro — o escuro de "ouro e madrepérola": a tela dos trabalhos do Hub em Windows
    /// e WSL e o terminal ao lado da tela web. Radix Colors, dark.ts, nos mesmos papéis de
    /// `pretorian_perola`; o fundo dos painéis é o `--terminal` de `tokens.css`. Superfície lisa:
    /// as áreas se separam pelo tom do fundo, e a linha divisória tem a cor da barra.
    pub fn pretorian_escuro() -> Self {
        Self {
            accent: Color::Rgb(203, 185, 159),
            panel_bg: Color::Rgb(20, 19, 24),
            sidebar_bg: Color::Rgb(26, 25, 27),
            active_row_bg: Color::Rgb(35, 34, 37),
            selection_bg: Color::Rgb(50, 48, 53),
            surface0: Color::Rgb(35, 34, 37),
            surface1: Color::Rgb(43, 41, 45),
            surface_dim: Color::Rgb(26, 25, 27),
            overlay0: Color::Rgb(124, 122, 133),
            overlay1: Color::Rgb(181, 178, 188),
            text: Color::Rgb(238, 238, 240),
            subtext0: Color::Rgb(181, 178, 188),
            mauve: Color::Rgb(203, 185, 159),
            green: Color::Rgb(31, 216, 164),
            yellow: Color::Rgb(255, 202, 22),
            red: Color::Rgb(255, 148, 157),
            blue: Color::Rgb(203, 185, 159),
            teal: Color::Rgb(181, 178, 188),
            peach: Color::Rgb(255, 202, 22),
        }
    }

    /// Edições claras de outro metal: a pérola com o destaque no passo 11 da escala do metal, a
    /// linha ativa no passo 3 e a seleção no passo 5 (Radix Colors, light.ts). Pedra, fundo dos
    /// painéis e estados continuam os da pérola.
    fn perola_com_metal(destaque: Color, linha_ativa: Color, selecao: Color) -> Self {
        Self {
            accent: destaque,
            active_row_bg: linha_ativa,
            selection_bg: selecao,
            mauve: destaque,
            blue: destaque,
            ..Self::pretorian_perola()
        }
    }

    /// Edição Amethyst: pérola com o metal em purple.
    pub fn amethyst() -> Self {
        Self::perola_com_metal(
            Color::Rgb(129, 69, 181),
            Color::Rgb(247, 237, 254),
            Color::Rgb(234, 213, 249),
        )
    }

    /// Edição Pink Diamond: pérola com o metal em pink.
    pub fn pink_diamond() -> Self {
        Self::perola_com_metal(
            Color::Rgb(194, 41, 138),
            Color::Rgb(254, 233, 245),
            Color::Rgb(246, 206, 231),
        )
    }

    // Radix Colors: https://github.com/radix-ui/colors/blob/master/src/light.ts (pink).
    pub fn pink() -> Self {
        Self {
            accent: Color::Rgb(194, 41, 138),
            panel_bg: Color::Rgb(255, 252, 254),
            sidebar_bg: Color::Rgb(254, 247, 251),
            active_row_bg: Color::Rgb(254, 233, 245),
            selection_bg: Color::Rgb(246, 206, 231),
            surface0: Color::Rgb(254, 233, 245),
            surface1: Color::Rgb(251, 220, 239),
            surface_dim: Color::Rgb(254, 247, 251),
            overlay0: Color::Rgb(194, 41, 138),
            overlay1: Color::Rgb(194, 41, 138),
            text: Color::Rgb(101, 18, 73),
            subtext0: Color::Rgb(194, 41, 138),
            mauve: Color::Rgb(194, 41, 138),
            green: Color::Rgb(194, 41, 138),
            yellow: Color::Rgb(194, 41, 138),
            red: Color::Rgb(101, 18, 73),
            blue: Color::Rgb(194, 41, 138),
            teal: Color::Rgb(194, 41, 138),
            peach: Color::Rgb(194, 41, 138),
        }
    }

    // Radix Colors: https://github.com/radix-ui/colors/blob/main/src/light.ts (sand, brown, crimson).
    pub fn zendataops() -> Self {
        Self {
            accent: Color::Rgb(203, 29, 99),
            panel_bg: Color::Rgb(253, 253, 252),
            sidebar_bg: Color::Rgb(249, 249, 248),
            active_row_bg: Color::Rgb(255, 233, 240),
            selection_bg: Color::Rgb(250, 206, 221),
            surface0: Color::Rgb(241, 240, 239),
            surface1: Color::Rgb(233, 232, 230),
            surface_dim: Color::Rgb(249, 249, 248),
            overlay0: Color::Rgb(129, 94, 70),
            overlay1: Color::Rgb(129, 94, 70),
            text: Color::Rgb(62, 51, 46),
            subtext0: Color::Rgb(129, 94, 70),
            mauve: Color::Rgb(203, 29, 99),
            green: Color::Rgb(129, 94, 70),
            yellow: Color::Rgb(129, 94, 70),
            red: Color::Rgb(203, 29, 99),
            blue: Color::Rgb(203, 29, 99),
            teal: Color::Rgb(129, 94, 70),
            peach: Color::Rgb(129, 94, 70),
        }
    }

    /// Terminal 16-color theme.
    #[cfg(test)]
    pub fn terminal() -> Self {
        Self {
            accent: Color::Blue,
            panel_bg: Color::Reset,
            sidebar_bg: Color::Reset,
            active_row_bg: Color::DarkGray,
            selection_bg: Color::Reset,
            surface0: Color::Reset,
            surface1: Color::DarkGray,
            surface_dim: Color::DarkGray,
            overlay0: Color::Gray,
            overlay1: Color::White,
            text: Color::Reset,
            subtext0: Color::Gray,
            mauve: Color::Gray,
            green: Color::Green,
            yellow: Color::Yellow,
            red: Color::LightRed,
            blue: Color::Blue,
            teal: Color::Cyan,
            peach: Color::Yellow,
        }
    }

    /// Resolve a theme by name. Returns None for unknown names.
    pub fn from_name(name: &str) -> Option<Self> {
        match crate::config::canonical_theme_name(name)? {
            "pretorian" => Some(Self::pretorian()),
            "pretorian-perola" => Some(Self::pretorian_perola()),
            "pretorian-escuro" => Some(Self::pretorian_escuro()),
            "amethyst" => Some(Self::amethyst()),
            "pink-diamond" => Some(Self::pink_diamond()),
            "pink" => Some(Self::pink()),
            "zendataops" => Some(Self::zendataops()),
            _ => None,
        }
    }

    /// Apply custom color overrides on top of this palette.
    pub fn with_overrides(mut self, custom: &crate::config::CustomThemeColors) -> Self {
        use crate::config::parse_color;
        if let Some(c) = &custom.accent {
            self.accent = parse_color(c);
        }
        if let Some(c) = &custom.panel_bg {
            self.panel_bg = parse_color(c);
        }
        if let Some(c) = &custom.sidebar_bg {
            self.sidebar_bg = parse_color(c);
        }
        if let Some(c) = &custom.active_row_bg {
            self.active_row_bg = parse_color(c);
        }
        if let Some(c) = &custom.selection_bg {
            self.selection_bg = parse_color(c);
        }
        if let Some(c) = &custom.surface0 {
            self.surface0 = parse_color(c);
        }
        if let Some(c) = &custom.surface1 {
            self.surface1 = parse_color(c);
        }
        if let Some(c) = &custom.surface_dim {
            self.surface_dim = parse_color(c);
        }
        if let Some(c) = &custom.overlay0 {
            self.overlay0 = parse_color(c);
        }
        if let Some(c) = &custom.overlay1 {
            self.overlay1 = parse_color(c);
        }
        if let Some(c) = &custom.text {
            self.text = parse_color(c);
        }
        if let Some(c) = &custom.subtext0 {
            self.subtext0 = parse_color(c);
        }
        if let Some(c) = &custom.mauve {
            self.mauve = parse_color(c);
        }
        if let Some(c) = &custom.green {
            self.green = parse_color(c);
        }
        if let Some(c) = &custom.yellow {
            self.yellow = parse_color(c);
        }
        if let Some(c) = &custom.red {
            self.red = parse_color(c);
        }
        if let Some(c) = &custom.blue {
            self.blue = parse_color(c);
        }
        if let Some(c) = &custom.teal {
            self.teal = parse_color(c);
        }
        if let Some(c) = &custom.peach {
            self.peach = parse_color(c);
        }
        self
    }

    pub fn with_mode_overrides(mut self, custom: &crate::config::ModeThemeColors) -> Self {
        use crate::config::parse_color;
        if let Some(c) = &custom.accent {
            self.accent = parse_color(c);
        }
        if let Some(c) = &custom.panel_bg {
            self.panel_bg = parse_color(c);
        }
        if let Some(c) = &custom.sidebar_bg {
            self.sidebar_bg = parse_color(c);
        }
        if let Some(c) = &custom.active_row_bg {
            self.active_row_bg = parse_color(c);
        }
        if let Some(c) = &custom.selection_bg {
            self.selection_bg = parse_color(c);
        }
        if let Some(c) = &custom.surface0 {
            self.surface0 = parse_color(c);
        }
        if let Some(c) = &custom.surface1 {
            self.surface1 = parse_color(c);
        }
        if let Some(c) = &custom.surface_dim {
            self.surface_dim = parse_color(c);
        }
        if let Some(c) = &custom.overlay0 {
            self.overlay0 = parse_color(c);
        }
        if let Some(c) = &custom.overlay1 {
            self.overlay1 = parse_color(c);
        }
        if let Some(c) = &custom.text {
            self.text = parse_color(c);
        }
        if let Some(c) = &custom.subtext0 {
            self.subtext0 = parse_color(c);
        }
        if let Some(c) = &custom.mauve {
            self.mauve = parse_color(c);
        }
        if let Some(c) = &custom.green {
            self.green = parse_color(c);
        }
        if let Some(c) = &custom.yellow {
            self.yellow = parse_color(c);
        }
        if let Some(c) = &custom.red {
            self.red = parse_color(c);
        }
        if let Some(c) = &custom.blue {
            self.blue = parse_color(c);
        }
        if let Some(c) = &custom.teal {
            self.teal = parse_color(c);
        }
        if let Some(c) = &custom.peach {
            self.peach = parse_color(c);
        }
        self
    }
}

/// Geometry for the server-rendered active-tab pane surface.
pub struct ViewState {
    pub terminal_area: Rect,
    pub pane_infos: Vec<PaneInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Navigate,
    Terminal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AgentPanelSort {
    #[default]
    Spaces,
    Priority,
}

#[derive(Debug, Clone)]
pub struct ThemeRuntimeConfig {
    pub manual_name: String,
    pub dark_name: String,
    pub light_name: String,
    pub auto_switch: bool,
    pub custom: Option<crate::config::CustomThemeColors>,
    pub legacy_accent: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    NeedsAttention,
    Finished,
    UpdateInstalled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastTarget {
    pub workspace_id: String,
    pub pane_id: PaneId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastNotification {
    pub kind: ToastKind,
    pub title: String,
    pub context: String,
    pub position: Option<crate::config::ToastHerdrPosition>,
    pub target: Option<ToastTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAgentNotification {
    pub pane_id: PaneId,
    pub workspace_id: String,
    pub agent_label: String,
    pub known_agent: Option<crate::detect::Agent>,
    pub kind: ToastKind,
    pub state: AgentState,
    pub deadline: std::time::Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentNotificationDelivery {
    pub pane_id: PaneId,
    pub workspace_id: String,
    pub agent_label: String,
    pub known_agent: Option<crate::detect::Agent>,
    pub kind: ToastKind,
    pub toast: Option<ToastNotification>,
    pub client_notification: Option<ToastNotification>,
    pub sound: Option<crate::sound::Sound>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyFeedback {
    pub message: String,
}

#[derive(Debug)]
pub struct ReleaseNotesState {
    pub version: String,
    pub body: String,
    pub scroll: u16,
    pub preview: bool,
}

#[derive(Debug)]
pub struct ProductAnnouncementState {
    pub version: String,
    pub id: String,
    pub title: String,
    pub body: String,
    pub scroll: u16,
    pub preview: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PaneFocusTarget {
    pub workspace_id: String,
    pub pane_id: PaneId,
}

/// All application state — pure data, no channels or async runtime.
/// Testable without PTYs or a tokio runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabBarStatusSegment {
    Zoom,
    Text(Option<String>),
}

pub struct AppState {
    pub terminals:
        std::collections::HashMap<crate::terminal::TerminalId, crate::terminal::TerminalState>,
    /// Terminal ids whose size is currently owned by a direct attach client.
    pub direct_attach_resize_locks: std::collections::HashSet<crate::terminal::TerminalId>,
    pub(crate) pane_id_aliases: std::collections::HashMap<u32, PaneId>,
    pub(crate) public_pane_id_aliases: std::collections::HashMap<String, PaneId>,
    pub workspaces: Vec<Workspace>,
    pub active: Option<usize>,
    pub(crate) previous_pane_focus: Option<PaneFocusTarget>,
    pub selected: usize,
    pub mode: Mode,
    pub should_quit: bool,
    /// Set when the headless server should ask attached clients to reload
    /// their client-local sound config from disk.
    pub request_client_config_reload: bool,
    pub worktree_directory: std::path::PathBuf,
    /// Latest endpoint-owned release notes, cached outside render paths.
    pub latest_release_notes: Option<crate::release_notes::ReleaseNotes>,
    pub product_announcement: Option<ProductAnnouncementState>,
    // Geometry of the most recently computed server pane surface.
    pub view: ViewState,
    // Notifications
    pub update_available: Option<String>,
    pub update_install_command: String,
    pub latest_release_notes_available: bool,
    pub update_dismissed: bool,
    pub config_diagnostic: Option<String>,
    pub toast: Option<ToastNotification>,
    pub pending_agent_notifications: std::collections::HashMap<PaneId, PendingAgentNotification>,
    /// Last reported focus state for the outer terminal hosting herdr.
    /// None means unsupported or not yet reported, which preserves active-pane suppression.
    pub outer_terminal_focus: Option<bool>,
    // Config
    pub prefix_keys: Vec<(KeyCode, KeyModifiers)>,
    /// Virtual terminal size (columns, rows) used when no client is attached.
    pub(crate) headless_size: (u16, u16),
    pub agent_panel_sort: AgentPanelSort,
    /// Transient session-wide projection override for the built-in Agents view.
    pub agent_view_override: Option<crate::api::schema::AgentViewSetParams>,
    pub sidebar_agents: crate::config::AgentsSidebarConfig,
    pub sidebar_spaces: crate::config::SpacesSidebarConfig,
    pub next_agent_state_change_seq: u64,
    pub confirm_close: bool,
    pub pane_borders: crate::config::PaneBordersConfig,
    pub pane_outer_borders: bool,
    pub pane_scrollbars: bool,
    pub pane_gaps: bool,
    pub show_agent_labels_on_pane_borders: bool,
    pub tab_bar_right: Vec<TabBarStatusSegment>,
    pub tab_bar_right_separator: String,
    /// Expose the focused pane's cursor anchor to the outer terminal even when
    /// the pane requested `?25l`. See `[experimental] reveal_hidden_cursor_for_cjk_ime`.
    pub reveal_hidden_cursor_for_cjk_ime: bool,
    /// Restrict cursor reveal to focused panes whose detected agent matches
    /// one of these. When false, apply to any focused pane.
    pub cjk_ime_agent_filter_configured: bool,
    pub cjk_ime_agents: Vec<crate::detect::Agent>,
    /// DECSCUSR shape parameter (1–6) for the IME anchor cursor.
    pub cjk_ime_cursor_shape: u8,
    pub kitty_graphics_enabled: bool,
    pub default_shell: String,
    pub pretorian_agente: Option<String>,
    pub pretorian_inicio_gerenciado: bool,
    pub pretorian_painel_gerenciado: bool,
    pub pretorian_aguarda_workspace: bool,
    pub pretorian_primeiro_agente_identificado: bool,
    pub pretorian_nivel: crate::config::NivelRaciocinio,
    pub shell_mode: crate::config::ShellModeConfig,
    pub new_terminal_cwd: NewTerminalCwdConfig,
    pub pane_scrollback_limit_bytes: usize,
    pub sound: SoundConfig,
    pub toast_config: ToastConfig,
    pub keybinds: Keybinds,
    /// UI color palette — all sidebar/UI colors centralized for theming.
    pub palette: Palette,
    /// Currently applied theme name (for settings UI).
    pub theme_name: String,
    /// Runtime theme configuration used to resolve manual and auto-switch palettes.
    pub theme_runtime: ThemeRuntimeConfig,
    /// Last known foreground host terminal appearance.
    pub host_terminal_appearance: Option<HostAppearance>,
    /// True when the foreground host explicitly reported appearance via Mode 2031.
    pub host_terminal_appearance_explicit: bool,
    /// Cached integration recommendations and detection manifest summaries.
    pub integration_recommendations: Vec<crate::integration::IntegrationRecommendation>,
    pub agent_manifest_summaries: Vec<crate::detect::manifest::AgentManifestSummary>,
    /// Cached remote detection manifest update diagnostics for runtime/API status.
    pub agent_manifest_update_status: crate::detect::manifest_update::ManifestUpdateStatus,
    /// Installed or linked plugins known to this running Herdr instance.
    pub(crate) installed_plugins: InstalledPluginRegistry,
    /// Pane ids opened through the plugin pane API.
    pub(crate) plugin_panes: std::collections::HashMap<PaneId, PluginPaneRecord>,
    /// Session-modal terminal popup. This is intentionally outside workspace layouts.
    pub(crate) popup_pane: Option<PopupPaneState>,
    /// Recent plugin action/event command executions.
    pub(crate) plugin_command_logs: Vec<crate::api::schema::PluginCommandLogInfo>,
    pub(crate) next_plugin_command_log_id: u64,
    pub(crate) plugin_commands_in_flight: usize,
    /// Resolved host terminal default colors for theming embedded panes.
    pub host_terminal_theme: TerminalTheme,
    /// Last known foreground host terminal cell size in pixels.
    pub(crate) host_cell_size: crate::kitty_graphics::HostCellSize,
    /// Set when a persisted session snapshot would change.
    pub session_dirty: bool,
    /// Terminal runtimes that should be shut down by the app/runtime layer
    /// after state has detached their terminal metadata.
    pub(crate) terminal_runtime_shutdowns: Vec<crate::terminal::TerminalId>,
}

impl AppState {
    pub(crate) fn mark_session_dirty(&mut self) {
        self.session_dirty = true;
    }

    pub(crate) fn remove_alias_shadowed_by_new_pane(&mut self, pane_id: PaneId) {
        self.pane_id_aliases.remove(&pane_id.raw());
    }

    pub(crate) fn pane_exposes_host_cursor(
        &self,
        _ws_idx: usize,
        _pane_id: crate::layout::PaneId,
    ) -> bool {
        true
    }

    pub(crate) fn refresh_agent_manifest_summaries(&mut self) {
        self.agent_manifest_summaries = crate::detect::manifest::manifest_summaries();
    }

    pub(crate) fn integration_updates_available(&self) -> bool {
        self.integration_recommendations
            .iter()
            .any(|recommendation| {
                recommendation.state == crate::integration::IntegrationStatusKind::Outdated
                    && recommendation.needs_install()
            })
    }

    /// Rows and columns a pane being created at `placement` will have once its
    /// tab is laid out, including tabs that are not on screen.
    pub(crate) fn new_pane_size(&self, placement: crate::ui::NewPanePlacement) -> (u16, u16) {
        crate::ui::new_pane_terminal_size(self, self.new_pane_area(), placement)
    }

    /// Rows and columns for every pane of a tab about to be built as `layout`,
    /// in pane order.
    pub(crate) fn new_layout_pane_sizes(
        &self,
        layout: &crate::layout::TileLayout,
    ) -> Vec<(u16, u16)> {
        crate::ui::new_layout_terminal_sizes(self, self.new_pane_area(), layout)
    }

    fn new_pane_area(&self) -> Rect {
        let area = self.view.terminal_area;
        if area.width == 0 || area.height == 0 {
            Rect::new(0, 0, self.headless_size.0, self.headless_size.1)
        } else {
            area
        }
    }

    /// Returns true when the given (workspace, tab, pane) refers to the
    /// currently focused pane in the active workspace's active tab.
    pub(crate) fn runtime_for_pane_in_workspace<'a>(
        &'a self,
        terminal_runtimes: &'a crate::terminal::TerminalRuntimeRegistry,
        ws_idx: usize,
        pane_id: crate::layout::PaneId,
    ) -> Option<&'a crate::terminal::TerminalRuntime> {
        #[cfg(test)]
        if let Some(runtime) = self.workspaces.get(ws_idx)?.test_runtimes.get(&pane_id) {
            return Some(runtime);
        }
        #[cfg(test)]
        if let Some(runtime) = self
            .workspaces
            .get(ws_idx)?
            .tabs
            .iter()
            .find_map(|tab| tab.runtimes.get(&pane_id))
        {
            return Some(runtime);
        }
        let terminal_id = self.workspaces.get(ws_idx)?.terminal_id(pane_id)?;
        terminal_runtimes.get(terminal_id)
    }

    pub(crate) fn pane_visible_on_active_surface(
        &self,
        ws_idx: usize,
        pane_id: crate::layout::PaneId,
    ) -> bool {
        if self.active != Some(ws_idx) {
            return false;
        }
        let Some(tab) = self
            .workspaces
            .get(ws_idx)
            .and_then(|workspace| workspace.active_tab())
        else {
            return false;
        };
        if tab.zoomed {
            tab.layout.focused() == pane_id
        } else {
            tab.layout.pane_ids().contains(&pane_id)
        }
    }

    pub fn is_active_pane(
        &self,
        ws_idx: usize,
        tab_idx: usize,
        pane_id: crate::layout::PaneId,
    ) -> bool {
        let Some(active_ws_idx) = self.active else {
            return false;
        };
        if ws_idx != active_ws_idx {
            return false;
        }
        let Some(ws) = self.workspaces.get(ws_idx) else {
            return false;
        };
        if tab_idx != ws.active_tab_index() {
            return false;
        }
        ws.active_tab().map(|tab| tab.layout.focused()) == Some(pane_id)
    }
}

#[cfg(test)]
pub fn key_matches(
    key: &crossterm::event::KeyEvent,
    expected_code: KeyCode,
    expected_mods: KeyModifiers,
) -> bool {
    crate::config::terminal_key_matches_combo(
        &crate::input::TerminalKey::from(*key),
        (expected_code, expected_mods),
    )
}

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

#[cfg(test)]
impl AppState {
    /// Create an AppState for testing — no channels, no PTYs.
    pub fn test_new() -> Self {
        Self {
            terminals: std::collections::HashMap::new(),
            direct_attach_resize_locks: std::collections::HashSet::new(),
            pane_id_aliases: std::collections::HashMap::new(),
            public_pane_id_aliases: std::collections::HashMap::new(),
            workspaces: Vec::new(),
            active: None,
            previous_pane_focus: None,
            selected: 0,
            mode: Mode::Navigate,
            should_quit: false,
            request_client_config_reload: false,
            worktree_directory: std::path::PathBuf::from("/tmp/herdr-worktrees"),
            latest_release_notes: None,
            product_announcement: None,
            view: ViewState {
                terminal_area: Rect::default(),
                pane_infos: Vec::new(),
            },
            update_available: None,
            update_install_command: "herdr update".into(),
            latest_release_notes_available: false,
            update_dismissed: false,
            config_diagnostic: None,
            toast: None,
            pending_agent_notifications: std::collections::HashMap::new(),
            outer_terminal_focus: None,
            prefix_keys: vec![(KeyCode::Char('b'), KeyModifiers::CONTROL)],
            headless_size: (
                crate::config::DEFAULT_HEADLESS_COLS,
                crate::config::DEFAULT_HEADLESS_ROWS,
            ),
            agent_panel_sort: AgentPanelSort::Spaces,
            agent_view_override: None,
            sidebar_agents: crate::config::AgentsSidebarConfig::default(),
            sidebar_spaces: crate::config::SpacesSidebarConfig::default(),
            next_agent_state_change_seq: 0,
            confirm_close: true,
            pane_borders: crate::config::PaneBordersConfig::Auto,
            pane_outer_borders: true,
            pane_scrollbars: true,
            pane_gaps: false,
            show_agent_labels_on_pane_borders: false,
            tab_bar_right: Vec::new(),
            tab_bar_right_separator: " ".into(),
            reveal_hidden_cursor_for_cjk_ime: false,
            cjk_ime_agent_filter_configured: false,
            cjk_ime_agents: Vec::new(),
            cjk_ime_cursor_shape: 2, // steady_block
            kitty_graphics_enabled: false,
            default_shell: String::new(),
            pretorian_agente: None,
            pretorian_inicio_gerenciado: false,
            pretorian_painel_gerenciado: false,
            pretorian_aguarda_workspace: false,
            pretorian_primeiro_agente_identificado: false,
            pretorian_nivel: crate::config::NivelRaciocinio::default(),
            shell_mode: crate::config::ShellModeConfig::Auto,
            new_terminal_cwd: NewTerminalCwdConfig::Follow,
            pane_scrollback_limit_bytes: crate::config::DEFAULT_SCROLLBACK_LIMIT_BYTES,
            sound: SoundConfig {
                enabled: false,
                ..SoundConfig::default()
            },
            toast_config: ToastConfig::default(),
            keybinds: Keybinds::default(),
            palette: Palette::catppuccin(),
            theme_name: "catppuccin".to_string(),
            theme_runtime: ThemeRuntimeConfig {
                manual_name: "catppuccin".to_string(),
                dark_name: "catppuccin".to_string(),
                light_name: "catppuccin-latte".to_string(),
                auto_switch: false,
                custom: None,
                legacy_accent: None,
            },
            host_terminal_appearance: None,
            host_terminal_appearance_explicit: false,
            integration_recommendations: Vec::new(),
            agent_manifest_summaries: Vec::new(),
            agent_manifest_update_status:
                crate::detect::manifest_update::ManifestUpdateStatus::default(),
            installed_plugins: std::collections::HashMap::new(),
            plugin_panes: std::collections::HashMap::new(),
            popup_pane: None,
            plugin_command_logs: Vec::new(),
            next_plugin_command_log_id: 1,
            plugin_commands_in_flight: 0,
            host_terminal_theme: TerminalTheme::default(),
            host_cell_size: crate::kitty_graphics::HostCellSize::default(),
            session_dirty: false,
            terminal_runtime_shutdowns: Vec::new(),
        }
    }

    /// Populate missing `TerminalState` entries for every pane so tests that
    /// read or write terminal metadata don't need to manually create them.
    pub fn ensure_test_terminals(&mut self) {
        use crate::terminal::TerminalState;
        for ws in &self.workspaces {
            for tab in &ws.tabs {
                for pane in tab.panes.values() {
                    if !self.terminals.contains_key(&pane.attached_terminal_id) {
                        let cwd = ws.identity_cwd.clone();
                        self.terminals.insert(
                            pane.attached_terminal_id.clone(),
                            TerminalState::new(pane.attached_terminal_id.clone(), cwd),
                        );
                    }
                }
            }
        }
    }

    pub fn test_with_adversarial_identity_state() -> Self {
        let mut state = Self::test_new();
        state.workspaces = vec![crate::workspace::Workspace::test_adversarial_identity_state()];
        state.active = Some(0);
        state.selected = 0;
        state.ensure_test_terminals();
        state
    }

    pub fn assert_invariants_for_test(&self) {
        if self.workspaces.is_empty() {
            assert!(
                self.active.is_none(),
                "empty app state must not have active workspace {:?}",
                self.active
            );
            assert_eq!(
                self.selected, 0,
                "empty app state should keep selected workspace at 0"
            );
            assert!(
                self.pane_id_aliases.is_empty(),
                "empty app state must not keep raw pane aliases"
            );
            assert!(
                self.public_pane_id_aliases.is_empty(),
                "empty app state must not keep public pane aliases"
            );
            assert!(
                self.previous_pane_focus.is_none(),
                "empty app state must not keep previous pane focus"
            );
            assert!(
                self.plugin_panes.is_empty(),
                "empty app state must not keep plugin pane records"
            );
            assert!(
                self.pending_agent_notifications.is_empty(),
                "empty app state must not keep pending agent notifications"
            );
            if let Some(toast) = &self.toast {
                assert!(
                    toast.target.is_none(),
                    "empty app state must not keep pane-targeted toast"
                );
            }
            return;
        }

        assert!(
            self.selected < self.workspaces.len(),
            "selected workspace {} out of bounds for {} workspaces",
            self.selected,
            self.workspaces.len()
        );
        let active = self
            .active
            .expect("non-empty app state must have active workspace");
        assert!(
            active < self.workspaces.len(),
            "active workspace {} out of bounds for {} workspaces",
            active,
            self.workspaces.len()
        );

        let mut workspace_ids = std::collections::HashSet::new();
        let mut workspace_id_to_idx = std::collections::HashMap::new();
        let mut pane_ids = std::collections::HashSet::new();
        let mut attached_terminal_ids = std::collections::HashSet::new();
        for (ws_idx, ws) in self.workspaces.iter().enumerate() {
            assert!(
                workspace_ids.insert(ws.id.clone()),
                "duplicate workspace id {} at workspace index {}",
                ws.id,
                ws_idx
            );
            workspace_id_to_idx.insert(ws.id.clone(), ws_idx);
            ws.assert_invariants_for_test();

            for tab in &ws.tabs {
                for (pane_id, pane) in &tab.panes {
                    assert!(
                        pane_ids.insert(*pane_id),
                        "pane {:?} appears in more than one workspace",
                        pane_id
                    );
                    assert!(
                        attached_terminal_ids.insert(pane.attached_terminal_id.clone()),
                        "terminal {} is attached to more than one app pane",
                        pane.attached_terminal_id
                    );
                    assert!(
                        self.terminals.contains_key(&pane.attached_terminal_id),
                        "pane {:?} is attached to missing terminal {}",
                        pane_id,
                        pane.attached_terminal_id
                    );
                }
            }
        }

        let assert_live_pane = |pane_id: PaneId, context: &str| {
            assert!(
                pane_ids.contains(&pane_id),
                "{context} references missing pane {:?}",
                pane_id
            );
        };
        let assert_workspace_pane = |workspace_id: &str, pane_id: PaneId, context: &str| {
            let ws_idx = workspace_id_to_idx
                .get(workspace_id)
                .copied()
                .unwrap_or_else(|| panic!("{context} references missing workspace {workspace_id}"));
            assert!(
                self.workspaces[ws_idx].pane_state(pane_id).is_some(),
                "{context} references pane {:?} outside workspace {}",
                pane_id,
                workspace_id
            );
        };
        for (&raw, &pane_id) in &self.pane_id_aliases {
            assert_live_pane(pane_id, &format!("raw pane alias {raw}"));
        }
        for (public_id, &pane_id) in &self.public_pane_id_aliases {
            assert_live_pane(pane_id, &format!("public pane alias {public_id}"));
        }
        if let Some(focus) = &self.previous_pane_focus {
            assert_workspace_pane(&focus.workspace_id, focus.pane_id, "previous pane focus");
        }
        if let Some(toast) = &self.toast {
            if let Some(target) = &toast.target {
                assert_workspace_pane(&target.workspace_id, target.pane_id, "toast target");
            }
        }
        for (&pane_id, notification) in &self.pending_agent_notifications {
            assert_eq!(
                pane_id, notification.pane_id,
                "pending agent notification map key must match payload pane id"
            );
            assert_workspace_pane(
                &notification.workspace_id,
                notification.pane_id,
                "pending agent notification",
            );
        }
        if let Some(popup) = &self.popup_pane {
            assert!(
                self.terminals.contains_key(&popup.terminal_id),
                "popup {:?} references missing terminal {}",
                popup.pane_id,
                popup.terminal_id
            );
            assert!(
                !attached_terminal_ids.contains(&popup.terminal_id),
                "popup terminal {} must not be attached to a tiled pane",
                popup.terminal_id
            );
        }
        for &pane_id in self.plugin_panes.keys() {
            assert_live_pane(pane_id, "plugin pane record");
        }
    }

    pub fn insert_test_runtime(
        &mut self,
        pane_id: crate::layout::PaneId,
        runtime: crate::terminal::TerminalRuntime,
    ) {
        if let Some(ws) = self
            .workspaces
            .iter_mut()
            .find(|ws| ws.terminal_id(pane_id).is_some())
        {
            ws.insert_test_runtime(pane_id, runtime);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;

    #[test]
    fn paleta_pretorian_equivale_ao_latte_com_overrides_do_lancador() {
        let cinza = Some("#686c75".to_string());
        let primaria = Some("#464c65".to_string());
        let custom = crate::config::CustomThemeColors {
            accent: primaria.clone(),
            panel_bg: Some("#ffffff".to_string()),
            sidebar_bg: Some("#f6f7f9".to_string()),
            active_row_bg: Some("#f1f3f5".to_string()),
            selection_bg: Some("#e0e4eb".to_string()),
            surface0: Some("#f1f3f5".to_string()),
            surface1: Some("#e0e4eb".to_string()),
            surface_dim: Some("#f6f7f9".to_string()),
            overlay0: cinza.clone(),
            overlay1: cinza.clone(),
            text: Some("#2f3344".to_string()),
            subtext0: cinza.clone(),
            mauve: primaria.clone(),
            green: cinza.clone(),
            yellow: cinza.clone(),
            red: Some("#a1514c".to_string()),
            blue: primaria,
            teal: cinza.clone(),
            peach: cinza,
            ..Default::default()
        };
        assert_eq!(
            Palette::catppuccin_latte().with_overrides(&custom),
            Palette::pretorian()
        );
        assert_eq!(Palette::from_name("pretorian"), Some(Palette::pretorian()));
    }

    #[test]
    fn cores_paineis_fixas_so_no_tema_pretorian() {
        let (texto, fundo) = Palette::pretorian()
            .cores_paineis_fixas("pretorian")
            .expect("tema Pretorian fixa as cores dos painéis");
        assert_eq!((texto.r, texto.g, texto.b), (47, 51, 68));
        assert_eq!((fundo.r, fundo.g, fundo.b), (255, 255, 255));
        assert!(Palette::pretorian()
            .cores_paineis_fixas("Pretorian")
            .is_some());
        assert!(Palette::catppuccin_latte()
            .cores_paineis_fixas("catppuccin-latte")
            .is_none());
        let mut transparente = Palette::pretorian();
        transparente.panel_bg = Color::Reset;
        assert!(transparente.cores_paineis_fixas("pretorian").is_none());
    }

    #[test]
    fn paleta_escura_do_pretorian_resolve_pelo_nome_e_pelo_apelido() {
        let escura = Palette::pretorian_escuro();
        for nome in ["pretorian-escuro", "Pretorian Escuro", "escuro"] {
            assert_eq!(Palette::from_name(nome).as_ref(), Some(&escura), "{nome}");
        }
        let (texto, fundo) = escura
            .cores_paineis_fixas("escuro")
            .expect("o tema escuro fixa as cores dos painéis");
        assert_eq!((texto.r, texto.g, texto.b), (238, 238, 240));
        assert_eq!((fundo.r, fundo.g, fundo.b), (20, 19, 24));
        // Superfície lisa: o tom separa conversa, barras e linhas; a divisória some na barra.
        assert_eq!(escura.surface_dim, escura.sidebar_bg);
        assert_ne!(escura.panel_bg, escura.sidebar_bg);
        assert_ne!(escura.sidebar_bg, escura.active_row_bg);
        assert_ne!(escura.active_row_bg, escura.selection_bg);
        for fundo in [escura.panel_bg, escura.sidebar_bg, escura.selection_bg] {
            assert!(contrast_ratio(escura.text, fundo) >= 7.0);
            assert!(contrast_ratio(escura.subtext0, fundo) >= 4.5);
            assert!(contrast_ratio(escura.red, fundo) >= 4.5);
        }
    }

    #[test]
    fn paleta_perola_do_pretorian_resolve_pelo_nome_e_pelo_apelido() {
        let perola = Palette::pretorian_perola();
        for nome in ["pretorian-perola", "Pretorian Perola", "claro"] {
            assert_eq!(Palette::from_name(nome).as_ref(), Some(&perola), "{nome}");
        }
        let (texto, fundo) = perola
            .cores_paineis_fixas("claro")
            .expect("o tema pérola fixa as cores dos painéis");
        assert_eq!((texto.r, texto.g, texto.b), (33, 31, 38));
        assert_eq!((fundo.r, fundo.g, fundo.b), (255, 255, 255));
        assert_eq!(perola.surface_dim, perola.sidebar_bg);
        assert_ne!(perola.panel_bg, perola.sidebar_bg);
        assert_ne!(perola.sidebar_bg, perola.active_row_bg);
        assert_ne!(perola.active_row_bg, perola.selection_bg);
        for fundo in [perola.panel_bg, perola.sidebar_bg, perola.selection_bg] {
            assert!(contrast_ratio(perola.text, fundo) >= 7.0);
        }
        for fundo in [perola.panel_bg, perola.sidebar_bg, perola.active_row_bg] {
            assert!(contrast_ratio(perola.subtext0, fundo) >= 4.5);
            assert!(contrast_ratio(perola.accent, fundo) >= 4.5);
            assert!(contrast_ratio(perola.red, fundo) >= 4.5);
        }
        // O mesmo ouro nos dois temas: passo 11 de gold, claro e escuro.
        assert_ne!(perola.accent, Palette::pretorian().accent);
        let escura = Palette::pretorian_escuro();
        for fundo in [escura.panel_bg, escura.sidebar_bg, escura.selection_bg] {
            assert!(contrast_ratio(escura.accent, fundo) >= 4.5);
        }
    }

    #[test]
    fn edicoes_resolvem_a_paleta_pelo_identificador() {
        for (edicao, paleta) in [
            ("madreperola", Palette::pretorian_perola()),
            ("black-gold", Palette::pretorian_escuro()),
            ("amethyst", Palette::amethyst()),
            ("pink-diamond", Palette::pink_diamond()),
        ] {
            assert_eq!(Palette::from_name(edicao), Some(paleta), "{edicao}");
        }
        assert_eq!(Palette::from_name("esmeralda"), None);
    }

    #[test]
    fn amethyst_e_pink_diamond_trocam_so_o_metal_da_perola() {
        let perola = Palette::pretorian_perola();
        // Passos 11, 3 e 5 de purple e de pink (Radix Colors, light.ts).
        for (nome, paleta, destaque, linha_ativa, selecao) in [
            (
                "amethyst",
                Palette::amethyst(),
                Color::Rgb(0x81, 0x45, 0xb5),
                Color::Rgb(0xf7, 0xed, 0xfe),
                Color::Rgb(0xea, 0xd5, 0xf9),
            ),
            (
                "pink-diamond",
                Palette::pink_diamond(),
                Color::Rgb(0xc2, 0x29, 0x8a),
                Color::Rgb(0xfe, 0xe9, 0xf5),
                Color::Rgb(0xf6, 0xce, 0xe7),
            ),
        ] {
            assert_eq!(
                (paleta.accent, paleta.mauve, paleta.blue),
                (destaque, destaque, destaque),
                "{nome}"
            );
            assert_eq!(paleta.active_row_bg, linha_ativa, "{nome}");
            assert_eq!(paleta.selection_bg, selecao, "{nome}");
            assert_eq!(
                Palette {
                    accent: perola.accent,
                    active_row_bg: perola.active_row_bg,
                    selection_bg: perola.selection_bg,
                    mauve: perola.mauve,
                    blue: perola.blue,
                    ..paleta.clone()
                },
                perola,
                "{nome}: pedra, fundo e estados são os da pérola"
            );
            let (texto, fundo) = paleta
                .cores_paineis_fixas(nome)
                .expect("a edição fixa as cores dos painéis");
            assert_eq!((texto.r, texto.g, texto.b), (33, 31, 38));
            assert_eq!((fundo.r, fundo.g, fundo.b), (255, 255, 255));
            for fundo in [paleta.panel_bg, paleta.sidebar_bg, paleta.selection_bg] {
                assert!(contrast_ratio(paleta.text, fundo) >= 7.0, "{nome}");
            }
            for fundo in [paleta.panel_bg, paleta.sidebar_bg, paleta.active_row_bg] {
                assert!(contrast_ratio(paleta.subtext0, fundo) >= 4.5, "{nome}");
                assert!(contrast_ratio(paleta.accent, fundo) >= 4.5, "{nome}");
                assert!(contrast_ratio(paleta.red, fundo) >= 4.5, "{nome}");
            }
            let linha = contrast_ratio(paleta.panel_bg, paleta.active_row_bg);
            assert!(linha >= 1.05, "{nome}");
        }
        assert_ne!(Palette::amethyst().accent, Palette::pink_diamond().accent);
    }

    #[test]
    fn new_pane_size_uses_headless_size_before_first_view() {
        let mut state = AppState::test_new();
        state.headless_size = (132, 41);
        state.pane_scrollbars = false;

        assert_eq!(
            state.new_pane_size(crate::ui::NewPanePlacement::Alone),
            (41, 132)
        );
    }

    #[test]
    fn agent_terminal_keeps_final_child_cursor_exposed() {
        let mut state = AppState::test_new();
        let ws = crate::workspace::Workspace::test_new("test");
        let pane_id = ws.tabs[0].root_pane;
        state.terminals.insert(
            ws.tabs[0].panes[&pane_id].attached_terminal_id.clone(),
            crate::terminal::TerminalState::new(
                ws.tabs[0].panes[&pane_id].attached_terminal_id.clone(),
                std::path::PathBuf::from("/tmp"),
            ),
        );
        state
            .terminals
            .get_mut(&ws.tabs[0].panes[&pane_id].attached_terminal_id)
            .expect("terminal state")
            .launch_argv = Some(vec!["codex".to_string()]);
        state.workspaces = vec![ws];

        assert!(state.pane_exposes_host_cursor(0, pane_id));
    }

    #[test]
    fn adversarial_identity_state_satisfies_app_invariants_after_mutation() {
        let mut state = AppState::test_with_adversarial_identity_state();
        state.assert_invariants_for_test();

        let ws = &mut state.workspaces[0];
        let active_public = ws.tabs[ws.active_tab].number;
        assert_ne!(ws.active_tab + 1, active_public);
        let new_pane = ws.test_split(ratatui::layout::Direction::Horizontal);
        assert!(ws.public_pane_number(new_pane).is_some());
        state.ensure_test_terminals();

        state.assert_invariants_for_test();
    }

    fn rgb_luminance(color: Color) -> f64 {
        let Color::Rgb(r, g, b) = color else {
            panic!("expected RGB color, got {color:?}");
        };
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }

    fn contrast_ratio(a: Color, b: Color) -> f64 {
        let (lighter, darker) = {
            let a = rgb_luminance(a);
            let b = rgb_luminance(b);
            (a.max(b), a.min(b))
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    #[test]
    fn built_in_active_rows_remain_visible_with_matching_terminal_backgrounds() {
        let name = "pretorian";
        let palette = Palette::pretorian();
        let background_contrast = contrast_ratio(palette.panel_bg, palette.active_row_bg);
        assert!(
            background_contrast >= 1.05,
            "active row blends into the matching terminal background for {name}: {background_contrast:.2}:1"
        );

        let text_contrast = contrast_ratio(palette.text, palette.active_row_bg);
        assert!(
            text_contrast >= 3.0,
            "active row text loses contrast for {name}: {text_contrast:.2}:1"
        );
    }

    #[test]
    fn built_in_selection_rows_stay_distinct_from_background_and_active_rows() {
        let name = "pretorian";
        let palette = Palette::pretorian();
        let background_contrast = contrast_ratio(palette.panel_bg, palette.selection_bg);
        assert!(
            background_contrast >= 1.05,
            "selection row blends into the matching terminal background for {name}: {background_contrast:.2}:1"
        );

        let text_contrast = contrast_ratio(palette.text, palette.selection_bg);
        assert!(
            text_contrast >= 3.0,
            "selection row text loses contrast for {name}: {text_contrast:.2}:1"
        );
        assert_ne!(
            palette.selection_bg, palette.active_row_bg,
            "selection row shares the active row color for {name}"
        );
    }

    #[test]
    fn tema_pretorian_fixa_o_fundo_da_barra_lateral() {
        // O fundo não depende do terminal hospedeiro.
        assert_ne!(Palette::pretorian().sidebar_bg, Color::Reset);
    }

    #[test]
    fn custom_sidebar_colors_override_the_defaults() {
        let custom = crate::config::CustomThemeColors {
            sidebar_bg: Some("#181825".to_string()),
            active_row_bg: Some("#313244".to_string()),
            selection_bg: Some("#45475a".to_string()),
            ..Default::default()
        };
        let palette = Palette::catppuccin().with_overrides(&custom);

        assert_eq!(palette.sidebar_bg, Color::Rgb(24, 24, 37));
        assert_eq!(palette.active_row_bg, Color::Rgb(49, 50, 68));
        assert_eq!(palette.selection_bg, Color::Rgb(69, 71, 90));
    }

    #[test]
    fn temas_removidos_nao_resolvem() {
        for name in ["catppuccin", "light", "terminal", "tokyo-night", "dracula"] {
            assert!(
                Palette::from_name(name).is_none(),
                "tema removido ainda resolve: {name}"
            );
        }
    }

    #[test]
    fn key_matches_requires_exact_modifiers() {
        assert!(key_matches(
            &KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL),
            KeyCode::Char('b'),
            KeyModifiers::CONTROL,
        ));

        assert!(!key_matches(
            &KeyEvent::new(
                KeyCode::Char('b'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
            KeyCode::Char('b'),
            KeyModifiers::CONTROL,
        ));
    }

    #[test]
    fn key_matches_letters_case_insensitively() {
        assert!(key_matches(
            &KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT),
            KeyCode::Char('b'),
            KeyModifiers::SHIFT,
        ));
    }
}

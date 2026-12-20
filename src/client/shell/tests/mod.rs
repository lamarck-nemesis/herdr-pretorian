use super::*;
use crate::api::schema::AgentStatus;
use crate::protocol::{
    ClientShellAgent, ClientShellPane, ClientShellTab, ClientShellWorktree, PaneSurfacePane,
    PaneSurfaceSplit, PaneSurfaceSplitDirection, SurfaceRect,
};
use crossterm::event::MouseEvent;
mod text_editing;

pub(super) fn snapshot() -> ClientShellSnapshot {
    ClientShellSnapshot {
        boot_id: "boot-1".into(),
        revision: 1,
        config_diagnostic: None,
        product_announcement: None,
        update_available: None,
        update_install_command: "herdr update".into(),
        server_keybindings_toml: None,
        latest_release_notes_available: false,
        integration_updates_available: false,
        worktree_directory: "/tmp/herdr-worktrees".into(),
        release_notes: None,
        focused_workspace_id: Some("ws_1".into()),
        focused_tab_id: Some("tab_1".into()),
        focused_pane_id: Some("pane_1".into()),
        tab_bar_right: Vec::new(),
        tab_bar_right_separator: " ".into(),
        agent_view_label: None,
        agent_order: Vec::new(),
        workspaces: vec![ClientShellWorkspace {
            workspace_id: "ws_1".into(),
            active_tab_id: "tab_1".into(),
            new_workspace_cwd: "/repo".into(),
            number: 1,
            label: "client-shell".into(),
            custom_label: false,
            branch: Some("main".into()),
            git_ahead_behind: None,
            tokens: Vec::new(),
            worktree: None,
            focused: true,
            agent_status: AgentStatus::Idle,
        }],
        tabs: vec![ClientShellTab {
            tab_id: "tab_1".into(),
            workspace_id: "ws_1".into(),
            number: 1,
            label: "1".into(),
            custom_label: false,
            zoomed: false,
            focused: true,
            agent_status: AgentStatus::Idle,
        }],
        panes: vec![ClientShellPane {
            pane_id: "pane_1".into(),
            workspace_id: "ws_1".into(),
            tab_id: "tab_1".into(),
            label: None,
            cwd: Some("/repo".into()),
            foreground_cwd: Some("/repo".into()),
            focused: true,
            right_click_passthrough: false,
        }],
        agents: Vec::new(),
        commands: Vec::new(),
    }
}

fn worktree_list_result(open_workspace_id: Option<&str>) -> crate::api::schema::ResponseResult {
    crate::api::schema::ResponseResult::WorktreeList {
        source: crate::api::schema::WorktreeSourceInfo {
            repo_key: "repo-key".into(),
            repo_name: "repo".into(),
            repo_root: "/repo".into(),
            source_checkout_path: "/repo".into(),
            source_workspace_id: Some("ws_1".into()),
        },
        worktrees: vec![crate::api::schema::WorktreeInfo {
            path: "/repo-feature".into(),
            branch: Some("feature".into()),
            is_bare: false,
            is_detached: false,
            is_prunable: false,
            is_linked_worktree: true,
            open_workspace_id: open_workspace_id.map(str::to_owned),
            label: "repo".into(),
        }],
    }
}

fn surface() -> PaneSurfaceFrame {
    let surface_buffer = Buffer::with_lines(["LIVE", "PANE"]);
    PaneSurfaceFrame {
        boot_id: "boot-1".into(),
        projection_revision: 1,
        surface_revision: 1,
        frame: FrameData::from_ratatui_buffer_with_hyperlinks(
            &surface_buffer,
            Some(crate::protocol::CursorState {
                x: 1,
                y: 1,
                visible: true,
                shape: 2,
            }),
            &[],
        ),
        panes: vec![PaneSurfacePane {
            pane_id: "pane_1".into(),
            content_revision: 0,
            rect: SurfaceRect {
                x: 0,
                y: 0,
                width: 4,
                height: 2,
            },
            inner_rect: SurfaceRect {
                x: 0,
                y: 0,
                width: 4,
                height: 2,
            },
            scrollbar_rect: None,
            scroll: None,
            focused: true,
            mouse_reporting: false,
            sgr_pixel_mouse: false,
            alternate_screen_active: false,
            pixel_width: 0,
            pixel_height: 0,
        }],
        splits: Vec::new(),
        popup: None,
        graphics: crate::protocol::SurfaceGraphicsScene::default(),
    }
}

fn frame_rows(frame: &FrameData) -> Vec<String> {
    frame
        .cells
        .chunks(frame.width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol.as_str()).collect())
        .collect()
}

/// Absolute cell position of `needle` inside `area`, for style assertions.
fn cell_symbol_position(frame: &FrameData, area: Rect, needle: &str) -> (u16, u16) {
    let rows = frame_rows(frame);
    for y in area.y..area.bottom().min(frame.height) {
        let row = &rows[y as usize];
        let slice = row
            .chars()
            .skip(area.x as usize)
            .take(area.width as usize)
            .collect::<String>();
        if let Some(byte) = slice.find(needle) {
            let column = slice[..byte].chars().count() as u16 + area.x;
            return (column, y);
        }
    }
    let visible = (area.y..area.bottom().min(frame.height))
        .map(|y| {
            rows[y as usize]
                .chars()
                .skip(area.x as usize)
                .take(area.width as usize)
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    panic!("symbol {needle:?} not found in {area:?}: {visible:?}");
}

fn pane_scroll_result(
    offset_from_bottom: u64,
    max_offset_from_bottom: u64,
    viewport_rows: u64,
) -> crate::api::schema::ResponseResult {
    crate::api::schema::ResponseResult::PaneInfo {
        pane: crate::api::schema::PaneInfo {
            pane_id: "pane_1".into(),
            terminal_id: "terminal_1".into(),
            workspace_id: "ws_1".into(),
            tab_id: "tab_1".into(),
            focused: true,
            cwd: None,
            foreground_cwd: None,
            restore_error: None,
            label: None,
            agent: None,
            title: None,
            terminal_title: None,
            terminal_title_stripped: None,
            display_agent: None,
            agent_status: crate::api::schema::AgentStatus::Unknown,
            state_labels: HashMap::new(),
            tokens: HashMap::new(),
            agent_session: None,
            scroll: Some(crate::api::schema::PaneScrollInfo {
                offset_from_bottom,
                max_offset_from_bottom,
                viewport_rows,
            }),
            revision: 0,
        },
    }
}

fn copy_search_result(
    matches: Vec<crate::api::schema::PaneTextRange>,
    current: Option<u32>,
) -> crate::api::schema::ResponseResult {
    let total = matches.len() as u64;
    crate::api::schema::ResponseResult::PaneCopySearch {
        pane_id: "pane_1".into(),
        content_revision: 0,
        matches,
        total,
        current,
        current_global: current.map(u64::from),
    }
}

fn surface_with_popup() -> PaneSurfaceFrame {
    let mut surface = surface();
    let popup_buffer = Buffer::with_lines(["popup-live", "", ""]);
    surface.popup = Some(Box::new(crate::protocol::ClientShellPopupSurface {
        terminal_id: "terminal-popup".into(),
        title: "popup title".into(),
        width: Some(crate::protocol::ClientShellPopupSize::Cells(12)),
        height: Some(crate::protocol::ClientShellPopupSize::Cells(5)),
        frame: FrameData::from_ratatui_buffer_with_hyperlinks(
            &popup_buffer,
            Some(crate::protocol::CursorState {
                x: 2,
                y: 1,
                visible: true,
                shape: 1,
            }),
            &[],
        ),
        mouse_reporting: true,
        sgr_pixel_mouse: false,
        pixel_width: 0,
        pixel_height: 0,
    }));
    surface
}

mod agents_worktrees_notifications;
mod chrome_context;
mod close_pane;
mod close_tab;
mod copy;
mod edicao_configuracoes;
mod endpoint_requests;
mod endpoints;
mod graphics;
mod input_conformance;
#[path = "input.rs"]
mod input_domain;
mod keybindings_settings;
mod link_hover;
mod mobile;
mod mouse_selection;
mod popup_focus_projection;
mod startup_overlays;
mod trabalhos;

#[test]
fn tema_pretorian_pinta_celulas_padrao_dos_paineis_com_as_cores_do_tema() {
    use ratatui::style::Color;

    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    let frame = state.compose(106, 20).expect("composed frame");
    let pane = state.hits.panes[0].clone();
    let cell = &frame.cells[usize::from(pane.inner_rect.y) * 106 + usize::from(pane.inner_rect.x)];
    assert_eq!(
        cell.bg,
        crate::protocol::color_to_u32(Color::Rgb(255, 255, 255))
    );
    assert_eq!(
        cell.fg,
        crate::protocol::color_to_u32(Color::Rgb(47, 51, 68))
    );

    let mut config = ClientShellConfig::from_config(&Config::default());
    config.theme_name = "tokyo-night".into();
    let mut state = ClientShellState::new(config);
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    let frame = state.compose(106, 20).expect("composed frame");
    let pane = state.hits.panes[0].clone();
    let cell = &frame.cells[usize::from(pane.inner_rect.y) * 106 + usize::from(pane.inner_rect.x)];
    assert_eq!(cell.bg, crate::protocol::color_to_u32(Color::Reset));
}

#[test]
fn pink_cobre_paineis_menu_e_popup_sem_fundos_do_tema_padrao() {
    use ratatui::style::Color;
    let palette = Palette::pink();
    let fundo = crate::protocol::color_to_u32(palette.panel_bg);
    let texto = crate::protocol::color_to_u32(palette.text);
    let (fg, bg) = palette.cores_paineis_fixas("pink").unwrap();
    assert_eq!((fg.r, fg.g, fg.b), (101, 18, 73));
    assert_eq!((bg.r, bg.g, bg.b), (255, 252, 254));
    for mode in 0..3 {
        let mut config = Config::default();
        config.theme.name = Some("pink".into());
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        state.set_snapshot(Box::new(snapshot()));
        state.set_pane_surface(if mode == 1 {
            surface_with_popup()
        } else {
            surface()
        });
        if mode == 2 {
            state.open_settings_overlay();
        }
        let frame = state.compose(106, 30).expect("quadro sintético");
        assert!(frame
            .cells
            .iter()
            .any(|cell| cell.bg == fundo && cell.fg == texto));
        for old in [
            Color::Rgb(255, 255, 255),
            Color::Rgb(246, 247, 249),
            Color::Rgb(241, 243, 245),
            Color::Rgb(224, 228, 235),
        ] {
            assert!(
                !frame
                    .cells
                    .iter()
                    .any(|cell| cell.bg == crate::protocol::color_to_u32(old)),
                "fundo antigo no modo {mode}: {old:?}"
            );
        }
        if mode == 0 {
            let pane = &state.hits.panes[0];
            let cell =
                &frame.cells[usize::from(pane.inner_rect.y) * 106 + usize::from(pane.inner_rect.x)];
            assert_eq!((cell.fg, cell.bg), (texto, fundo));
        }
    }
}

#[test]
fn edicoes_pintam_a_aba_ativa_a_barra_lateral_e_os_paineis() {
    for (edicao, palette) in [
        ("madreperola", Palette::pretorian_perola()),
        ("black-gold", Palette::pretorian_escuro()),
        ("amethyst", Palette::amethyst()),
        ("pink-diamond", Palette::pink_diamond()),
    ] {
        let mut config = Config::default();
        config.theme.name = Some(edicao.into());
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        assert_eq!(state.config.palette, palette, "{edicao}");
        state.set_snapshot(Box::new(snapshot()));
        state.set_pane_surface(surface());
        let buffer = state.compose(140, 30).unwrap().to_ratatui_buffer().unwrap();
        let aba = state.hits.tabs[0].0;
        assert_eq!(buffer[(aba.x, aba.y)].bg, palette.accent, "{edicao}");
        let menu = state.hits.global_launcher;
        let fundo_da_barra = buffer[(menu.x, menu.y)].bg;
        assert_eq!(fundo_da_barra, palette.sidebar_bg, "{edicao}");
        let nova = state.hits.new_workspace;
        assert!(
            (nova.x..nova.right()).any(|x| buffer[(x, nova.y)].fg == palette.accent),
            "{edicao}: botão da barra no destaque"
        );
        let pasta = state.hits.workspaces[0].rect;
        assert!(
            (pasta.x..pasta.right()).any(|x| buffer[(x, pasta.y)].bg == palette.active_row_bg),
            "{edicao}: pasta em foco na linha ativa"
        );
        let painel = state.hits.panes[0].inner_rect;
        let fundo_do_painel = buffer[(painel.x, painel.y)].bg;
        assert_eq!(fundo_do_painel, palette.panel_bg, "{edicao}");
    }
}

#[test]
fn zendataops_cobre_paineis_menu_e_popup_sem_fundos_do_tema_padrao() {
    use ratatui::style::Color;
    let palette = Palette::zendataops();
    let fundo = crate::protocol::color_to_u32(palette.panel_bg);
    let texto = crate::protocol::color_to_u32(palette.text);
    let (fg, bg) = palette.cores_paineis_fixas("zendataops").unwrap();
    assert_eq!((fg.r, fg.g, fg.b), (62, 51, 46));
    assert_eq!((bg.r, bg.g, bg.b), (253, 253, 252));
    for mode in 0..3 {
        let mut config = Config::default();
        config.theme.name = Some("zendataops".into());
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
        state.set_snapshot(Box::new(snapshot()));
        state.set_pane_surface(if mode == 1 {
            surface_with_popup()
        } else {
            surface()
        });
        if mode == 2 {
            state.open_settings_overlay();
        }
        let frame = state.compose(106, 30).expect("quadro sintético");
        assert!(frame
            .cells
            .iter()
            .any(|cell| cell.bg == fundo && cell.fg == texto));
        for old in [
            Color::Rgb(255, 255, 255),
            Color::Rgb(246, 247, 249),
            Color::Rgb(241, 243, 245),
            Color::Rgb(224, 228, 235),
        ] {
            assert!(
                !frame
                    .cells
                    .iter()
                    .any(|cell| cell.bg == crate::protocol::color_to_u32(old)),
                "fundo antigo no modo {mode}: {old:?}"
            );
        }
        if mode == 0 {
            let pane = &state.hits.panes[0];
            let cell =
                &frame.cells[usize::from(pane.inner_rect.y) * 106 + usize::from(pane.inner_rect.x)];
            assert_eq!((cell.fg, cell.bg), (texto, fundo));
        }
    }
}

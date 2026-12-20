use super::super::conta::tests::Ponte;
use super::super::conta::Conta;
use super::*;
use std::time::{Duration, Instant};

const TODAS: [&str; 4] = crate::app::EDICOES;
const NOMES: [&str; 4] = ["Madre-pérola", "Black Gold", "Amethyst", "Pink Diamond"];

/// Terminal vestido com a edição, com as configurações abertas na seção da edição e a leitura
/// pedida na abertura já recolhida pela estação.
fn aberto(ponte: &Ponte, edicao: &str) -> ClientShellState {
    let mut config = Config::default();
    config.theme.name = Some(edicao.into());
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state.conta = Conta::at(Some(ponte.0.clone()));
    state.open_settings_overlay();
    let mut outcome = ClientShellInput::default();
    state.select_settings_section(ClientSettingsSection::Edicao, &mut outcome);
    assert_eq!(ponte.pedido()["action"], "load");
    state
}

fn quadro(state: &mut ClientShellState) -> (Vec<String>, Buffer) {
    let frame = state.compose(140, 40).unwrap();
    (frame_rows(&frame), frame.to_ratatui_buffer().unwrap())
}

fn clicar(state: &mut ClientShellState, rect: Rect) {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};
    state.handle_raw_events(vec![crate::raw_input::RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + 6,
        row: rect.y,
        modifiers: KeyModifiers::empty(),
    })]);
}

/// Passa o tempo do intervalo de leitura e devolve o que o terminal decidiu.
fn responder(state: &mut ClientShellState) -> ClientShellInput {
    let mut outcome = ClientShellInput::default();
    state.tick_conta(Instant::now() + Duration::from_secs(1), &mut outcome);
    outcome
}

fn pede_recarga(outcome: &ClientShellInput) -> bool {
    outcome.actions.iter().any(|action| {
        matches!(
            action,
            ClientShellAction::Endpoint { request, .. }
                if matches!(request.method, crate::api::schema::Method::ServerReloadConfig(_))
        )
    })
}

fn selecionada(state: &ClientShellState) -> usize {
    let Some(ClientShellOverlay::Settings(settings)) = state.overlay.as_ref() else {
        panic!("configurações abertas");
    };
    settings.selected
}

#[test]
fn configuracoes_mostram_a_conta_e_as_edicoes_nas_quatro_edicoes() {
    for (posicao, edicao) in TODAS.into_iter().enumerate() {
        let ponte = Ponte::nova();
        ponte.estado("ready", edicao, &TODAS, None);
        let mut state = aberto(&ponte, edicao);
        let palette = Palette::from_name(edicao).unwrap();
        assert_eq!(state.config.palette, palette, "{edicao}");
        let (linhas, buffer) = quadro(&mut state);
        let texto = linhas.join("\n");
        for esperado in [
            "Bruno Teste",
            "bruno@exemplo.test",
            "Advogado · Contencioso",
            "Legal Ops",
            "2.1.0",
        ] {
            assert!(texto.contains(esperado), "{edicao}: {esperado}\n{texto}");
        }
        let (aba, secao) = state.hits.settings_tabs[2];
        assert_eq!(secao, ClientSettingsSection::Edicao);
        assert_eq!(buffer[(aba.x, aba.y)].bg, palette.accent, "{edicao}");
        let linhas_das_edicoes = state.hits.settings_choices.clone();
        assert_eq!(linhas_das_edicoes.len(), 4, "{edicao}");
        for (indice, (rect, _)) in linhas_das_edicoes.into_iter().enumerate() {
            let linha = &linhas[rect.y as usize];
            let marca = if indice == posicao { "◆" } else { "◇" };
            let esperado = format!("{marca} ██ {}", NOMES[indice]);
            assert!(linha.contains(&esperado), "{edicao}: {linha}");
            let amostra = Palette::from_name(TODAS[indice]).unwrap();
            let celula = &buffer[(rect.x + 3, rect.y)];
            let cores = (amostra.accent, amostra.panel_bg);
            assert_eq!((celula.fg, celula.bg), cores, "{edicao}");
            let fundo = if indice == posicao {
                palette.accent
            } else {
                palette.panel_bg
            };
            assert_eq!(buffer[(rect.x, rect.y)].bg, fundo, "{edicao}: {indice}");
        }
    }
}

#[test]
fn escolher_a_edicao_veste_a_paleta_na_hora_e_recarrega_o_servidor() {
    let ponte = Ponte::nova();
    ponte.estado("ready", "madreperola", &TODAS, None);
    let mut state = aberto(&ponte, "madreperola");
    quadro(&mut state);
    let (rect, _) = state.hits.settings_choices[2];
    clicar(&mut state, rect);
    let pedido = ponte.pedido();
    assert_eq!(pedido["action"], "edition");
    assert_eq!(pedido["edition"], "amethyst");
    let (linhas, _) = quadro(&mut state);
    let linha = &linhas[rect.y as usize];
    assert!(linha.contains("◆ ██ Amethyst …"), "{linha}");
    assert_eq!(state.config.palette, Palette::pretorian_perola());

    ponte.estado("saved", "amethyst", &TODAS, pedido["id"].as_str());
    let outcome = responder(&mut state);
    assert!(outcome.repaint && pede_recarga(&outcome));
    assert_eq!(state.config.palette, Palette::amethyst());
    assert_eq!(state.config.theme_name, "amethyst");
    let (linhas, buffer) = quadro(&mut state);
    let linha = &linhas[rect.y as usize];
    assert!(linha.contains("◆ ██ Amethyst") && !linha.contains('…'), "{linha}");
    let (aba, _) = state.hits.settings_tabs[2];
    assert_eq!(buffer[(aba.x, aba.y)].bg, Palette::amethyst().accent);
    let painel = state.hits.panes[0].inner_rect;
    let fundo_do_painel = buffer[(painel.x, painel.y)].bg;
    assert_eq!(fundo_do_painel, Palette::amethyst().panel_bg);
}

#[test]
fn troca_confirmada_depois_de_fechar_as_configuracoes_ainda_veste_a_edicao() {
    let ponte = Ponte::nova();
    ponte.estado("ready", "madreperola", &TODAS, None);
    let mut state = aberto(&ponte, "madreperola");
    state.handle_input_bytes(b"\x1b[B");
    state.handle_input_bytes(b"\r");
    let pedido = ponte.pedido();
    assert_eq!(pedido["edition"], "black-gold");
    state.cancel_settings_overlay();
    ponte.estado("saved", "black-gold", &TODAS, pedido["id"].as_str());
    let outcome = responder(&mut state);
    assert!(pede_recarga(&outcome));
    assert_eq!(state.config.palette, Palette::pretorian_escuro());
    assert!(!responder(&mut state).repaint, "sem pedido, nada a ler");
}

#[test]
fn edicao_bloqueada_tem_marca_propria_e_nao_se_escolhe() {
    let ponte = Ponte::nova();
    ponte.estado("ready", "madreperola", &["madreperola", "amethyst"], None);
    let mut state = aberto(&ponte, "madreperola");
    let (linhas, buffer) = quadro(&mut state);
    let texto = linhas.join("\n");
    for esperado in [
        "◆ ██ Madre-pérola",
        "× ██ Black Gold",
        "◇ ██ Amethyst",
        "× ██ Pink Diamond",
    ] {
        assert!(texto.contains(esperado), "{esperado}\n{texto}");
    }
    let escolhiveis: Vec<usize> = state.hits.settings_choices.iter().map(|c| c.1).collect();
    assert_eq!(escolhiveis, [0, 2]);
    let (primeira, _) = state.hits.settings_choices[0];
    let bloqueada = Rect::new(primeira.x, primeira.y + 1, primeira.width, 1);
    let apagada = state.config.palette.overlay0;
    assert_eq!(buffer[(bloqueada.x + 6, bloqueada.y)].fg, apagada);
    clicar(&mut state, bloqueada);
    assert!(!ponte.0.join("request.json").exists());

    state.handle_input_bytes(b"\x1b[B");
    assert_eq!(selecionada(&state), 2, "a seleção salta a bloqueada");
    state.handle_input_bytes(b"\x1b[B");
    assert_eq!(selecionada(&state), 2, "depois da última liberada não há para onde ir");
    state.handle_input_bytes(b"\x1b[A");
    assert_eq!(selecionada(&state), 0);
    state.handle_input_bytes(b"\r");
    assert!(!ponte.0.join("request.json").exists(), "a edição em uso não gera pedido");
}

#[test]
fn recusa_da_estacao_devolve_a_marca_e_mantem_a_paleta() {
    let ponte = Ponte::nova();
    ponte.estado("ready", "madreperola", &TODAS, None);
    let mut state = aberto(&ponte, "madreperola");
    state.handle_input_bytes(b"\x1b[B");
    state.handle_input_bytes(b"\r");
    let pedido = ponte.pedido();
    assert_eq!(pedido["edition"], "black-gold");
    let texto = quadro(&mut state).0.join("\n");
    assert!(texto.contains("◆ ██ Black Gold …"), "{texto}");
    assert!(texto.contains("◇ ██ Madre-pérola"), "{texto}");

    let liberadas = ["madreperola", "amethyst", "pink-diamond"];
    ponte.estado("refused", "madreperola", &liberadas, pedido["id"].as_str());
    let outcome = responder(&mut state);
    assert!(outcome.repaint && !pede_recarga(&outcome));
    assert_eq!(state.config.palette, Palette::pretorian_perola());
    assert_eq!(selecionada(&state), 0, "a seleção volta à edição em uso");
    let texto = quadro(&mut state).0.join("\n");
    assert!(texto.contains("◆ ██ Madre-pérola"), "{texto}");
    assert!(texto.contains("× ██ Black Gold"), "{texto}");
    assert!(!texto.contains('…'), "{texto}");
}

#[test]
fn sem_a_ponte_da_estacao_a_secao_da_edicao_nao_aparece() {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state.open_settings_overlay();
    let texto = quadro(&mut state).0.join("\n");
    assert!(texto.contains("Alertas") && !texto.contains("Edição"), "{texto}");
    assert_eq!(state.hits.settings_tabs.len(), 2);
    let mut outcome = ClientShellInput::default();
    state.select_settings_section(ClientSettingsSection::Sound, &mut outcome);
    state.handle_input_bytes(b"\t");
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Settings(ClientSettingsOverlay {
            section: ClientSettingsSection::Usuario,
            ..
        }))
    ));
}

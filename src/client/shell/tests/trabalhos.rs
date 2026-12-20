use super::super::arranjo::{Arranjo, ConteudoApoio};
use super::super::trabalhos::{Trabalhos, FILA_DE_TESTE};
use super::*;

fn estado(snapshot: ClientShellSnapshot) -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(snapshot));
    state.set_pane_surface(surface());
    state
}

/// O que a estação faz ao exportar `PRETORIAN_TRABALHOS_FILA`, com a fila já lida.
fn ligar_trabalhos(state: &mut ClientShellState) {
    state.trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, state.snapshot.as_deref());
    state.arranjo.com_trabalhos = true;
}

fn tela(state: &mut ClientShellState) -> String {
    state.set_pane_surface(surface());
    frame_rows(&state.compose(140, 30).expect("tela").frame).join("\n")
}

fn clicar(state: &mut ClientShellState, area: Rect) -> ClientShellInput {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x + 1,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    })])
}

#[test]
fn sem_a_fila_da_estacao_a_tela_nao_ganha_trabalhos() {
    let mut state = estado(snapshot());
    assert!(state.trabalhos.visivel().is_none());
    assert!(!state.arranjo.com_trabalhos);
    let antes = tela(&mut state);
    assert!(!antes.contains("Trabalhos") && !antes.contains("Aguardando você"));
    assert!(state.hits.trabalhos_secao.visao(0).is_none());

    // A barra de apoio continua só com os lembretes.
    state.arranjo.atual = Arranjo::ComApoio;
    let com_apoio = tela(&mut state);
    assert!(com_apoio.contains("Lembretes") && !com_apoio.contains("Trabalhos"));
    assert_eq!(state.hits.apoio_abas.len(), 1);
    assert!(state.hits.trabalhos_fila.linha(0).is_none());
}

#[test]
fn visao_escolhida_na_barra_lateral_abre_a_fila_na_barra_de_apoio() {
    let mut state = estado(snapshot());
    ligar_trabalhos(&mut state);
    let inicial = tela(&mut state);
    for esperado in [
        "Trabalhos",
        "Aguardando você",
        "Entrada",
        "Atrasadas",
        "▾ Atividades",
        "Acompanhamentos",
        "▸ Compromissos",
        "+ Nova Pasta",
    ] {
        assert!(inicial.contains(esperado), "{esperado}\n{inicial}");
    }
    assert_eq!(state.arranjo.atual, Arranjo::Conversa);

    // Visão "Todas" das atividades.
    let todas = state.hits.trabalhos_secao.visao(4).unwrap();
    let escolha = clicar(&mut state, todas);
    assert!(escolha.repaint);
    assert!(escolha.resize, "o servidor precisa saber da nova largura");
    assert_eq!(state.arranjo.atual, Arranjo::ComApoio);
    assert_eq!(state.arranjo.conteudo, ConteudoApoio::Trabalhos);
    let fila = tela(&mut state);
    for esperado in [
        "ATIVIDADES",
        "● Hub ao vivo",
        "4 abertos · 2 atrasados",
        "ATRASADA · 2",
        "Contestação",
        "fatal 18/12",
        "Prazo · Maria Souza",
        "HOJE · 1",
        "NESTA SEMANA · 1",
    ] {
        assert!(fila.contains(esperado), "{esperado}\n{fila}");
    }
    assert!(!fila.contains("Reunião de alinhamento"));
    assert_eq!(state.hits.apoio_abas.len(), 2);

    // Escolher o trabalho mostra a ação; sem a porta da estação, o pedido vira texto de erro.
    let linha = state.hits.trabalhos_fila.linha(0).unwrap();
    assert!(clicar(&mut state, linha).repaint);
    let escolhido = tela(&mut state);
    assert!(escolhido.contains(" Abrir conversa "), "{escolhido}");
    let conversa = state.hits.trabalhos_fila.conversa().unwrap();
    assert!(clicar(&mut state, conversa).repaint);
    let recusado = tela(&mut state);
    assert!(
        recusado.contains("A porta das conversas não foi informada"),
        "{recusado}"
    );

    // A navegação da barra de apoio volta aos lembretes.
    let lembretes = state.hits.apoio_abas[0].0;
    clicar(&mut state, lembretes);
    assert_eq!(state.arranjo.conteudo, ConteudoApoio::Lembretes);
    assert!(!tela(&mut state).contains("ATRASADA · 2"));
}

#[test]
fn pasta_anotada_mostra_o_titulo_da_atividade_e_recebe_o_foco() {
    let mut anotada = snapshot();
    anotada.workspaces[0].tokens = vec![("hub_item".into(), "p1".into())];
    let mut state = estado(anotada);
    let antes = tela(&mut state);
    assert!(antes.contains("client-shell") && !antes.contains("Contestação"));

    ligar_trabalhos(&mut state);
    let depois = tela(&mut state);
    assert!(depois.contains("Contestação"), "{depois}");
    assert!(depois.matches("client-shell").count() < antes.matches("client-shell").count());

    // Visão "Atrasadas".
    let atrasadas = state.hits.trabalhos_secao.visao(3).unwrap();
    clicar(&mut state, atrasadas);
    tela(&mut state);
    let linha = state.hits.trabalhos_fila.linha(0).unwrap();
    let escolha = clicar(&mut state, linha);
    let foco = escolha.actions.iter().any(|acao| match acao {
        ClientShellAction::Endpoint { request, .. } => matches!(
            &request.method,
            crate::api::schema::Method::WorkspaceFocus(alvo) if alvo.workspace_id == "ws_1"
        ),
        _ => false,
    });
    assert!(foco, "a pasta da atividade recebe o foco");
    assert!(tela(&mut state).contains(" + chat "));
}

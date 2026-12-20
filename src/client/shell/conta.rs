//! Conta e edição nas configurações. A estação publica `estado.json` e atende `request.json` na
//! pasta privada de `PRETORIAN_CONFIGURACOES`, no mesmo arranjo do Sobre Você; o terminal não
//! fala com a rede.
use super::{ClientShellInput, ClientShellOverlay, ClientShellState, PendingEndpointKind};
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
/// Sem resposta da estação neste prazo, a marca volta à edição em uso.
const PRAZO: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub(crate) struct Dados {
    pub nome: String,
    pub email: String,
    pub cargo: String,
    pub funcao: String,
    pub centauro: String,
    pub versao: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct Edicao {
    pub id: String,
    pub nome: String,
    pub liberada: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Estado {
    version: u8,
    status: String,
    request_id: Option<String>,
    conta: Dados,
    edicoes: Vec<Edicao>,
    edicao: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Novidade {
    Nenhuma,
    Mudou,
    /// A estação confirmou a troca: o terminal veste esta edição.
    Aplicar(String),
}

pub(crate) struct Conta {
    pub dados: Dados,
    pub edicoes: Vec<Edicao>,
    pub em_uso: String,
    pub status: String,
    path: Option<PathBuf>,
    directory_identity: Option<String>,
    pending: Option<(String, Option<String>, Instant)>,
    last_poll: Option<Instant>,
}

impl std::fmt::Debug for Conta {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Conta")
            .field("status", &self.status)
            .field("em_uso", &self.em_uso)
            .finish_non_exhaustive()
    }
}

impl Default for Conta {
    fn default() -> Self {
        Self::at(None)
    }
}

fn texto_valido(texto: &str) -> bool {
    texto.chars().count() <= 200 && !texto.chars().any(char::is_control)
}

impl Conta {
    pub fn new() -> Self {
        // A estação de quem roda a suíte não entra nos testes.
        if cfg!(test) {
            return Self::at(None);
        }
        Self::at(
            std::env::var_os("PRETORIAN_CONFIGURACOES")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        )
    }

    pub(super) fn at(path: Option<PathBuf>) -> Self {
        let directory_identity = path
            .as_deref()
            .and_then(|p| crate::platform::private_bridge_identity(p).ok());
        let mut value = Self {
            dados: Dados::default(),
            edicoes: Vec::new(),
            em_uso: String::new(),
            status: "unavailable".into(),
            path,
            directory_identity,
            pending: None,
            last_poll: None,
        };
        value.poll(Instant::now());
        value
    }

    pub fn disponivel(&self) -> bool {
        self.status != "unavailable"
    }

    pub fn ocupada(&self) -> bool {
        self.pending.is_some()
    }

    pub fn trocando(&self) -> bool {
        matches!(self.pending, Some((_, Some(_), _)))
    }

    /// A edição que a lista marca: a pedida, enquanto a estação não responde; depois, a em uso.
    pub fn marcada(&self) -> &str {
        match &self.pending {
            Some((_, Some(edicao), _)) => edicao,
            _ => &self.em_uso,
        }
    }

    pub fn open(&mut self) {
        if self.pending.is_none() {
            self.request(None);
        }
    }

    /// Pede a troca para a edição da posição; a que está em uso, a bloqueada e a troca em
    /// andamento não geram pedido. A leitura pedida ao abrir a seção não segura a troca.
    pub fn escolher(&mut self, indice: usize) -> bool {
        let Some(edicao) = self.edicoes.get(indice) else {
            return false;
        };
        if !edicao.liberada || edicao.id == self.em_uso || self.trocando() {
            return false;
        }
        let id = edicao.id.clone();
        self.request(Some(&id))
    }

    fn directory(&self) -> std::io::Result<&std::path::Path> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| std::io::Error::other("Ponte ausente."))?;
        if !path.is_absolute()
            || path
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        {
            return Err(std::io::Error::other("Ponte inválida."));
        }
        if Some(crate::platform::private_bridge_identity(path)?) != self.directory_identity {
            return Err(std::io::Error::other("Ponte substituída."));
        }
        Ok(path)
    }

    fn read_state(&self) -> std::io::Result<Estado> {
        let path = self.directory()?.join("estado.json");
        crate::platform::validate_private_bridge(&path, false)?;
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(65537)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 65536 {
            return Err(std::io::Error::other("Estado excede limite."));
        }
        let mut state: Estado = serde_json::from_slice(&bytes)?;
        let conta = &state.conta;
        let textos = [
            &conta.nome,
            &conta.email,
            &conta.cargo,
            &conta.funcao,
            &conta.centauro,
            &conta.versao,
        ];
        let estados = [
            "loading",
            "ready",
            "saving",
            "saved",
            "refused",
            "error",
            "unavailable",
        ];
        if state.version != 1
            || !estados.contains(&state.status.as_str())
            || state.edicoes.len() > 16
            || !textos.into_iter().all(|texto| texto_valido(texto))
            || !state.edicoes.iter().all(|e| texto_valido(&e.nome))
        {
            return Err(std::io::Error::other("Estado inválido."));
        }
        // Edição que este terminal não sabe pintar fica fora da lista.
        state
            .edicoes
            .retain(|e| crate::app::EDICOES.contains(&e.id.as_str()));
        Ok(state)
    }

    pub fn poll(&mut self, now: Instant) -> Novidade {
        if self.path.is_none()
            || self
                .last_poll
                .is_some_and(|last| now.duration_since(last) < Duration::from_millis(300))
        {
            return Novidade::Nenhuma;
        }
        self.last_poll = Some(now);
        let vencido = self
            .pending
            .as_ref()
            .is_some_and(|(_, _, desde)| now.duration_since(*desde) >= PRAZO);
        match self.read_state() {
            Ok(state) => match self.receive(state) {
                Novidade::Nenhuma if vencido => {
                    self.pending = None;
                    Novidade::Mudou
                }
                novidade => novidade,
            },
            // Leitura que falha no meio de uma troca não derruba o pedido antes do prazo.
            Err(_) if self.pending.is_some() && !vencido => Novidade::Nenhuma,
            Err(_) if self.pending.is_none() && !self.disponivel() => Novidade::Nenhuma,
            Err(_) => {
                self.pending = None;
                self.status = "unavailable".into();
                Novidade::Mudou
            }
        }
    }

    fn receive(&mut self, state: Estado) -> Novidade {
        if let Some((id, _, _)) = &self.pending {
            if state.request_id.as_deref() != Some(id.as_str()) {
                return Novidade::Nenhuma;
            }
        }
        let mudou = (&self.dados, &self.edicoes, &self.em_uso, &self.status)
            != (&state.conta, &state.edicoes, &state.edicao, &state.status);
        let anterior = std::mem::replace(&mut self.em_uso, state.edicao);
        self.dados = state.conta;
        self.edicoes = state.edicoes;
        self.status = state.status;
        if matches!(self.status.as_str(), "loading" | "saving") {
            return if mudou {
                Novidade::Mudou
            } else {
                Novidade::Nenhuma
            };
        }
        let respondeu = self.pending.take().is_some();
        // Vale também para a troca feita em outra janela desta estação.
        let trocou = matches!(self.status.as_str(), "ready" | "saved")
            && !anterior.is_empty()
            && anterior != self.em_uso;
        if trocou {
            Novidade::Aplicar(self.em_uso.clone())
        } else if mudou || respondeu {
            Novidade::Mudou
        } else {
            Novidade::Nenhuma
        }
    }

    fn request(&mut self, edicao: Option<&str>) -> bool {
        let id = format!(
            "{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            NEXT_REQUEST.fetch_add(1, Ordering::Relaxed)
        );
        let action = if edicao.is_some() { "edition" } else { "load" };
        let payload =
            serde_json::json!({"id": id, "action": action, "edition": edicao.unwrap_or("")});
        let result = (|| -> std::io::Result<()> {
            let directory = self.directory()?;
            let temporary = directory.join(format!(
                ".request-{}-{}",
                std::process::id(),
                NEXT_REQUEST.fetch_add(1, Ordering::Relaxed)
            ));
            let mut file = crate::platform::create_private_state_file(&temporary)?;
            let result = (|| -> std::io::Result<()> {
                file.write_all(&serde_json::to_vec(&payload)?)?;
                file.sync_all()?;
                // hard_link publica o arquivo completo sem substituir um pedido ainda pendente.
                std::fs::hard_link(&temporary, directory.join("request.json"))
            })();
            drop(file);
            let _ = std::fs::remove_file(temporary);
            result
        })();
        if result.is_ok() {
            self.pending = Some((id, edicao.map(str::to_owned), Instant::now()));
        }
        result.is_ok()
    }
}

impl ClientShellState {
    /// Lê a resposta da estação enquanto as configurações estão abertas ou há troca pedida; a
    /// troca confirmada veste a edição na hora e manda o servidor reler a configuração.
    pub(crate) fn tick_conta(&mut self, now: Instant, outcome: &mut ClientShellInput) {
        if !self.conta.ocupada() && !matches!(self.overlay, Some(ClientShellOverlay::Settings(_))) {
            return;
        }
        let novidade = self.conta.poll(now);
        if novidade == Novidade::Nenhuma {
            return;
        }
        // A seleção não fica sobre a edição que a estação acabou de bloquear.
        let marcada = self.posicao_da_edicao_marcada();
        if let Some(ClientShellOverlay::Settings(settings)) = self.overlay.as_mut() {
            let liberada = self
                .conta
                .edicoes
                .get(settings.selected)
                .is_some_and(|edicao| edicao.liberada);
            if settings.section == super::ClientSettingsSection::Edicao && !liberada {
                settings.selected = marcada;
            }
        }
        match novidade {
            Novidade::Nenhuma => {}
            Novidade::Mudou => outcome.repaint = true,
            Novidade::Aplicar(edicao) => {
                self.vestir_edicao(&edicao);
                self.push_endpoint_method_with_kind(
                    crate::api::schema::Method::ServerReloadConfig(
                        crate::api::schema::EmptyParams::default(),
                    ),
                    PendingEndpointKind::ReloadConfig,
                    outcome,
                );
                outcome.repaint = true;
            }
        }
    }

    fn vestir_edicao(&mut self, edicao: &str) {
        let Some(runtime) = crate::app::client_theme_runtime_da_edicao(edicao) else {
            return;
        };
        self.config.palette = crate::app::client_palette_for_appearance(
            &runtime,
            crate::terminal_theme::HostAppearance::Dark,
        );
        self.config.theme_name = runtime.manual_name.clone();
        self.config.theme_runtime = runtime;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::client::shell) struct Ponte(pub PathBuf);

    impl Ponte {
        pub fn nova() -> Self {
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "conta-{}-{}",
                std::process::id(),
                NEXT_REQUEST.fetch_add(1, Ordering::Relaxed)
            ));
            crate::platform::create_remote_private_dir(&path).unwrap();
            Self(path)
        }

        /// Publica o estado como a estação: as quatro edições, com as liberadas e a em uso.
        pub fn estado(&self, status: &str, em_uso: &str, liberadas: &[&str], id: Option<&str>) {
            let nomes = ["Madre-pérola", "Black Gold", "Amethyst", "Pink Diamond"];
            let edicoes: Vec<_> = crate::app::EDICOES
                .iter()
                .zip(nomes)
                .map(|(edicao, nome)| {
                    serde_json::json!({
                        "id": edicao,
                        "nome": nome,
                        "liberada": liberadas.contains(edicao),
                    })
                })
                .collect();
            let conta = serde_json::json!({
                "nome": "Bruno Teste",
                "email": "bruno@exemplo.test",
                "cargo": "Advogado",
                "funcao": "Contencioso",
                "centauro": "Legal Ops",
                "versao": "2.1.0",
            });
            let estado = serde_json::json!({
                "version": 1,
                "status": status,
                "requestId": id,
                "conta": conta,
                "edicoes": edicoes,
                "edicao": em_uso,
            });
            let path = self.0.join("estado.json");
            let _ = std::fs::remove_file(&path);
            let mut file = crate::platform::create_private_state_file(&path).unwrap();
            file.write_all(&serde_json::to_vec(&estado).unwrap())
                .unwrap();
        }

        pub fn pedido(&self) -> serde_json::Value {
            let path = self.0.join("request.json");
            let value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            std::fs::remove_file(path).unwrap();
            value
        }

        pub fn ler(&self, conta: &mut Conta) -> Novidade {
            conta.last_poll = None;
            conta.poll(Instant::now())
        }
    }

    impl Drop for Ponte {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const TODAS: [&str; 4] = crate::app::EDICOES;

    #[test]
    fn conta_le_o_estado_e_pede_a_troca_pela_ponte() {
        let ponte = Ponte::nova();
        ponte.estado("ready", "madreperola", &TODAS, None);
        let mut conta = Conta::at(Some(ponte.0.clone()));
        assert_eq!(conta.dados.nome, "Bruno Teste");
        assert_eq!(conta.edicoes.len(), 4);
        assert_eq!(conta.marcada(), "madreperola");
        assert!(!conta.escolher(0), "a edição em uso não gera pedido");
        assert!(conta.escolher(2));
        assert_eq!(conta.marcada(), "amethyst");
        assert!(!conta.escolher(3), "um pedido por vez");
        let pedido = ponte.pedido();
        assert_eq!(pedido["action"], "edition");
        assert_eq!(pedido["edition"], "amethyst");
        let id = pedido["id"].as_str().unwrap();
        ponte.estado("saved", "amethyst", &TODAS, Some("outro"));
        assert_eq!(ponte.ler(&mut conta), Novidade::Nenhuma);
        ponte.estado("saving", "madreperola", &TODAS, Some(id));
        ponte.ler(&mut conta);
        assert_eq!(conta.marcada(), "amethyst");
        ponte.estado("saved", "amethyst", &TODAS, Some(id));
        assert_eq!(ponte.ler(&mut conta), Novidade::Aplicar("amethyst".into()));
        assert_eq!((conta.marcada(), conta.ocupada()), ("amethyst", false));
    }

    #[test]
    fn conta_recusada_devolve_a_marca_e_bloqueia_a_edicao() {
        let ponte = Ponte::nova();
        ponte.estado("ready", "madreperola", &TODAS, None);
        let mut conta = Conta::at(Some(ponte.0.clone()));
        assert!(conta.escolher(3));
        assert_eq!(conta.marcada(), "pink-diamond");
        let pedido = ponte.pedido();
        let liberadas = ["madreperola", "black-gold", "amethyst"];
        ponte.estado("refused", "madreperola", &liberadas, pedido["id"].as_str());
        assert_eq!(ponte.ler(&mut conta), Novidade::Mudou);
        assert_eq!(conta.marcada(), "madreperola");
        assert!(!conta.edicoes[3].liberada);
        assert!(!conta.escolher(3), "edição bloqueada não gera pedido");
        assert!(!ponte.0.join("request.json").exists());
    }

    #[test]
    fn conta_sem_resposta_da_estacao_devolve_a_marca() {
        let ponte = Ponte::nova();
        ponte.estado("ready", "black-gold", &TODAS, None);
        let mut conta = Conta::at(Some(ponte.0.clone()));
        assert!(conta.escolher(0));
        conta.last_poll = None;
        assert_eq!(conta.poll(Instant::now() + PRAZO), Novidade::Mudou);
        assert_eq!((conta.marcada(), conta.ocupada()), ("black-gold", false));
    }

    #[test]
    fn conta_sem_ponte_ou_com_estado_invalido_fica_indisponivel() {
        assert!(!Conta::at(None).disponivel());
        let ponte = Ponte::nova();
        let mut conta = Conta::at(Some(ponte.0.clone()));
        assert!(!conta.disponivel());
        ponte.estado("ready", "amethyst", &["amethyst", "esmeralda"], None);
        assert_eq!(ponte.ler(&mut conta), Novidade::Mudou);
        assert!(conta.disponivel());
        ponte.estado("pronto", "amethyst", &TODAS, None);
        assert_eq!(ponte.ler(&mut conta), Novidade::Mudou);
        assert!(!conta.disponivel());
    }
}

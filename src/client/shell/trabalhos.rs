//! Trabalhos do Hub na tela do terminal, para Windows e WSL, onde não há tela web.
//!
//! A estação lê o Hub e publica a fila no arquivo de `PRETORIAN_TRABALHOS_FILA`. O terminal só
//! lê esse arquivo, no máximo uma vez por segundo e fora do desenho, e guarda a última leitura
//! boa. Escolher um trabalho e abrir a conversa são pedidos à porta da estação, indicada por
//! `PRETORIAN_TRABALHOS_PYTHON` e `PRETORIAN_TRABALHOS_PORTA` (`abrir --item=`,
//! `selecionar --item= --visao=` e `chat --item=`), sempre em thread. Sem a variável da fila,
//! nada disto aparece.
//!
//! Nenhuma chamada ao Hub nem regra de negócio mora aqui.

use super::render::{display_width, put_right_text, put_text};
use super::*;
use crate::api::schema::AgentStatus;
use ratatui::style::Color;
use std::ffi::OsString;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

const FILA_ENV: &str = "PRETORIAN_TRABALHOS_FILA";
const PYTHON_ENV: &str = "PRETORIAN_TRABALHOS_PYTHON";
const PORTA_ENV: &str = "PRETORIAN_TRABALHOS_PORTA";
const INTERVALO: Duration = Duration::from_secs(1);
/// O mesmo limite com que a estação lê a própria cópia da fila.
const LIMITE_ARQUIVO: u64 = 8 * 1024 * 1024;
/// A estação relê o Hub a cada 30 s; passado o triplo, a leitura deixa de valer como atual.
const VALIDADE_SEGUNDOS: i64 = 90;
const ESPERA_SELECAO: Duration = Duration::from_secs(20);
/// A porta espera o agente da conversa nova ficar pronto antes de responder.
const ESPERA_CONVERSA: Duration = Duration::from_secs(300);
/// Anotação que a estação grava na pasta da atividade.
const CHAVE_ITEM: &str = "hub_item";
/// Linhas da barra lateral que continuam com as ações e as pastas.
const PASTAS_MINIMAS: u16 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Situacao {
    Atrasada,
    Hoje,
    Semana,
    Futura,
    SemPrazo,
}

impl Situacao {
    const TODAS: [Self; 5] = [
        Self::Atrasada,
        Self::Hoje,
        Self::Semana,
        Self::Futura,
        Self::SemPrazo,
    ];

    fn ler(texto: &str) -> Option<Self> {
        match texto {
            "atrasada" => Some(Self::Atrasada),
            "hoje" => Some(Self::Hoje),
            "semana" => Some(Self::Semana),
            "futura" => Some(Self::Futura),
            "sem_prazo" => Some(Self::SemPrazo),
            _ => None,
        }
    }

    fn rotulo(self) -> &'static str {
        match self {
            Self::Atrasada => "ATRASADA",
            Self::Hoje => "HOJE",
            Self::Semana => "NESTA SEMANA",
            Self::Futura => "FUTURA",
            Self::SemPrazo => "SEM DATA",
        }
    }

    fn cor(self, palette: &Palette) -> Color {
        match self {
            Self::Atrasada => palette.red,
            Self::Hoje => palette.yellow,
            Self::Semana => palette.subtext0,
            Self::Futura | Self::SemPrazo => palette.overlay0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tipo {
    Tarefa,
    Prazo,
    Acompanhamento,
    Atividade,
    Reuniao,
    Audiencia,
    Pericia,
    Compromisso,
}

impl Tipo {
    fn ler(texto: &str) -> Option<Self> {
        match texto {
            "tarefa" => Some(Self::Tarefa),
            "prazo" => Some(Self::Prazo),
            "acompanhamento" => Some(Self::Acompanhamento),
            "atividade" => Some(Self::Atividade),
            "reuniao" => Some(Self::Reuniao),
            "audiencia" => Some(Self::Audiencia),
            "pericia" => Some(Self::Pericia),
            "compromisso" => Some(Self::Compromisso),
            _ => None,
        }
    }

    fn rotulo(self) -> &'static str {
        match self {
            Self::Tarefa => "Tarefa",
            Self::Prazo => "Prazo",
            Self::Acompanhamento => "Acompanhamento",
            Self::Atividade => "Atividade",
            Self::Reuniao => "Reunião",
            Self::Audiencia => "Audiência",
            Self::Pericia => "Perícia",
            Self::Compromisso => "Compromisso",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EstadoHub {
    Atual,
    Desatualizado,
    SemSessao,
    Recusado,
    SemLeitura,
}

impl EstadoHub {
    fn ler(texto: &str) -> Self {
        match texto {
            "atual" => Self::Atual,
            "desatualizado" => Self::Desatualizado,
            "sem-sessao" => Self::SemSessao,
            "recusado" => Self::Recusado,
            _ => Self::SemLeitura,
        }
    }

    fn rotulo(self) -> &'static str {
        match self {
            Self::Atual => "Hub ao vivo",
            Self::Desatualizado => "Hub sem resposta",
            Self::SemSessao => "Entre no Pretorian",
            Self::Recusado => "Sem acesso ao Hub",
            Self::SemLeitura => "Lendo o Hub",
        }
    }

    fn aviso(self) -> Option<&'static str> {
        match self {
            Self::SemSessao => Some("Entre no Pretorian para ver seus trabalhos do Hub."),
            Self::Recusado => {
                Some("Sua conta não tem acesso à Área de Trabalho do Hub neste ambiente.")
            }
            Self::Desatualizado => {
                Some("O Hub não respondeu às últimas leituras. A lista abaixo é a última recebida.")
            }
            Self::Atual | Self::SemLeitura => None,
        }
    }

    fn cor(self, palette: &Palette) -> Color {
        match self {
            Self::Atual => palette.green,
            Self::Desatualizado => palette.yellow,
            Self::SemSessao | Self::Recusado => palette.red,
            Self::SemLeitura => palette.overlay0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    id: String,
    tipo: Tipo,
    compromisso: bool,
    titulo: String,
    cliente: String,
    rotulo_data: String,
    situacao: Situacao,
    novo: bool,
}

#[derive(serde::Deserialize)]
struct ItemBruto {
    #[serde(default)]
    id: String,
    #[serde(default)]
    tipo: String,
    #[serde(default)]
    grupo: String,
    #[serde(default)]
    titulo: Option<String>,
    #[serde(default)]
    cliente: Option<String>,
    #[serde(default, rename = "rotuloData")]
    rotulo_data: Option<String>,
    #[serde(default)]
    situacao: String,
    #[serde(default)]
    novo: bool,
}

impl ItemBruto {
    /// Item fora do formato da estação é ignorado, como na tela web.
    fn pronto(self) -> Option<Item> {
        let compromisso = match self.grupo.as_str() {
            "atividades" => false,
            "compromissos" => true,
            _ => return None,
        };
        if !id_seguro(&self.id) {
            return None;
        }
        let titulo = texto_curto(self.titulo.as_deref().unwrap_or(""), 200);
        Some(Item {
            tipo: Tipo::ler(&self.tipo)?,
            situacao: Situacao::ler(&self.situacao)?,
            id: self.id,
            compromisso,
            titulo: if titulo.is_empty() {
                "Sem título".into()
            } else {
                titulo
            },
            cliente: texto_curto(self.cliente.as_deref().unwrap_or(""), 120),
            rotulo_data: texto_curto(self.rotulo_data.as_deref().unwrap_or(""), 24),
            novo: self.novo,
        })
    }
}

#[derive(serde::Deserialize)]
struct ArquivoBruto {
    versao: u64,
    #[serde(default)]
    estado: String,
    #[serde(default, rename = "lidoEm")]
    lido_em: Option<String>,
    itens: Vec<serde_json::Value>,
    #[serde(default)]
    incompleto: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Leitura {
    estado: EstadoHub,
    /// Instante da última leitura boa do Hub, em segundos desde 1970.
    lido_em: Option<i64>,
    incompleto: bool,
    itens: Vec<Item>,
}

fn interpretar(texto: &str) -> Option<Leitura> {
    let bruto: ArquivoBruto = serde_json::from_str(texto).ok()?;
    if bruto.versao != 1 {
        return None;
    }
    Some(Leitura {
        estado: EstadoHub::ler(&bruto.estado),
        lido_em: bruto.lido_em.as_deref().and_then(instante_unix),
        incompleto: bruto.incompleto,
        itens: bruto
            .itens
            .into_iter()
            .filter_map(|item| serde_json::from_value::<ItemBruto>(item).ok())
            .filter_map(ItemBruto::pronto)
            .collect(),
    })
}

/// O identificador vai para a linha de comando da porta: só o formato que a estação aceita.
fn id_seguro(id: &str) -> bool {
    let letra = |c: char| c.is_ascii_alphanumeric() || c == '_';
    id.len() <= 80 && id.starts_with(letra) && id.chars().all(|c| letra(c) || c == '-')
}

fn texto_curto(texto: &str, limite: usize) -> String {
    texto
        .chars()
        .filter(|c| !c.is_control())
        .take(limite)
        .collect()
}

/// `AAAA-MM-DDTHH:MM:SSZ`, como a estação grava `lidoEm`, em segundos desde 1970.
fn instante_unix(texto: &str) -> Option<i64> {
    let (data, hora) = texto.strip_suffix('Z')?.split_once('T')?;
    let mut data = data.splitn(3, '-');
    let mut hora = hora.splitn(3, ':');
    let dia = time::Date::from_calendar_date(
        data.next()?.parse().ok()?,
        time::Month::try_from(data.next()?.parse::<u8>().ok()?).ok()?,
        data.next()?.parse().ok()?,
    )
    .ok()?;
    let relogio = time::Time::from_hms(
        hora.next()?.parse().ok()?,
        hora.next()?.parse().ok()?,
        hora.next()?.parse().ok()?,
    )
    .ok()?;
    Some(
        time::PrimitiveDateTime::new(dia, relogio)
            .assume_utc()
            .unix_timestamp(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grupo {
    Geral,
    Atividades,
    Compromissos,
}

impl Grupo {
    fn titulo(self) -> &'static str {
        match self {
            Self::Geral => "Visão geral",
            Self::Atividades => "Atividades",
            Self::Compromissos => "Compromissos",
        }
    }

    fn titulo_maiusculo(self) -> &'static str {
        match self {
            Self::Geral => "VISÃO GERAL",
            Self::Atividades => "ATIVIDADES",
            Self::Compromissos => "COMPROMISSOS",
        }
    }

    /// Posição em `Trabalhos::grupos_abertos`; a visão geral fica sempre aberta.
    fn recolhivel(self) -> Option<usize> {
        match self {
            Self::Geral => None,
            Self::Atividades => Some(0),
            Self::Compromissos => Some(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filtro {
    Aguardando,
    Entrada,
    Situacao(Situacao),
    Atividades,
    Compromissos,
    Tipo(Tipo),
}

struct Visao {
    /// Identificador que a estação grava na seleção.
    id: &'static str,
    grupo: Grupo,
    rotulo: &'static str,
    filtro: Filtro,
}

const fn visao(id: &'static str, grupo: Grupo, rotulo: &'static str, filtro: Filtro) -> Visao {
    Visao {
        id,
        grupo,
        rotulo,
        filtro,
    }
}

const TOTAL_VISOES: usize = 12;

/// As visões do trilho do Hub, as mesmas da tela web da estação e na mesma ordem.
static VISOES: [Visao; TOTAL_VISOES] = [
    visao(
        "geral:aguardando",
        Grupo::Geral,
        "Aguardando você",
        Filtro::Aguardando,
    ),
    visao("geral:entrada", Grupo::Geral, "Entrada", Filtro::Entrada),
    visao(
        "geral:hoje",
        Grupo::Geral,
        "Hoje",
        Filtro::Situacao(Situacao::Hoje),
    ),
    visao(
        "geral:atrasadas",
        Grupo::Geral,
        "Atrasadas",
        Filtro::Situacao(Situacao::Atrasada),
    ),
    visao("atividades", Grupo::Atividades, "Todas", Filtro::Atividades),
    visao(
        "atividades:tarefas",
        Grupo::Atividades,
        "Tarefas",
        Filtro::Tipo(Tipo::Tarefa),
    ),
    visao(
        "atividades:prazos",
        Grupo::Atividades,
        "Prazos",
        Filtro::Tipo(Tipo::Prazo),
    ),
    visao(
        "atividades:acompanhamentos",
        Grupo::Atividades,
        "Acompanhamentos",
        Filtro::Tipo(Tipo::Acompanhamento),
    ),
    visao(
        "compromissos",
        Grupo::Compromissos,
        "Todos",
        Filtro::Compromissos,
    ),
    visao(
        "compromissos:reunioes",
        Grupo::Compromissos,
        "Reuniões",
        Filtro::Tipo(Tipo::Reuniao),
    ),
    visao(
        "compromissos:audiencias",
        Grupo::Compromissos,
        "Audiências",
        Filtro::Tipo(Tipo::Audiencia),
    ),
    visao(
        "compromissos:pericias",
        Grupo::Compromissos,
        "Perícias",
        Filtro::Tipo(Tipo::Pericia),
    ),
];

/// Estado do agente nas conversas da atividade, lido das abas da pasta anotada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Conversa {
    Aguardando,
    Trabalhando,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Vinculo {
    espaco: String,
    conversa: Option<Conversa>,
}

/// Linhas da fila da visão escolhida, na ordem em que aparecem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Linha {
    Vazia,
    Grupo(Situacao, usize),
    Titulo(usize),
    Detalhe(usize),
    Acao(usize),
}

struct Aviso {
    texto: String,
    erro: bool,
}

#[derive(Clone)]
struct Porta {
    python: OsString,
    programa: OsString,
}

struct Resposta {
    /// Trabalho cuja conversa estava abrindo; `None` na seleção.
    conversa: Option<String>,
    resultado: Result<Option<String>, String>,
}

/// As threads que chamam a porta deixam a resposta aqui; o tique recolhe.
type Respostas = Arc<Mutex<Vec<Resposta>>>;

fn trancar(respostas: &Mutex<Vec<Resposta>>) -> MutexGuard<'_, Vec<Resposta>> {
    respostas.lock().unwrap_or_else(|erro| erro.into_inner())
}

/// Retângulos de clique da seção da barra lateral.
#[derive(Default)]
pub(super) struct CliquesSecao {
    visoes: Vec<(Rect, usize)>,
    grupos: Vec<(Rect, usize)>,
}

impl CliquesSecao {
    #[cfg(test)]
    pub(super) fn visao(&self, n: usize) -> Option<Rect> {
        self.visoes
            .iter()
            .find(|(_, visao)| *visao == n)
            .map(|(area, _)| *area)
    }
}

/// Retângulos de clique da fila na barra de apoio.
#[derive(Default)]
pub(crate) struct CliquesFila {
    /// Área de cada linha e o identificador do trabalho dela: uma leitura nova entre o desenho
    /// e o clique pode mudar a ordem da fila.
    linhas: Vec<(Rect, String)>,
    conversa: Option<(Rect, String)>,
    anterior: Rect,
    proxima: Rect,
    pagina: usize,
    rolagem_maxima: usize,
}

impl CliquesFila {
    #[cfg(test)]
    pub(super) fn linha(&self, n: usize) -> Option<Rect> {
        self.linhas.get(n).map(|(area, _)| *area)
    }

    #[cfg(test)]
    pub(super) fn conversa(&self) -> Option<Rect> {
        self.conversa.as_ref().map(|(area, _)| *area)
    }
}

pub(super) struct Trabalhos {
    arquivo: Option<PathBuf>,
    porta: Option<Porta>,
    consulta: Option<Instant>,
    /// Tamanho e data do arquivo na última vez em que foi lido; igual, não é relido.
    assinatura: Option<(u64, Option<SystemTime>)>,
    leitura: Option<Leitura>,
    hub: EstadoHub,
    /// Minutos desde a última leitura boa do Hub, quando ela está vencida.
    atraso_minutos: Option<i64>,
    /// Trabalho → pasta anotada com ele e estado das conversas.
    vinculos: HashMap<String, Vinculo>,
    /// Pasta anotada → título da atividade.
    titulos: HashMap<String, String>,
    visao: usize,
    /// Atividades e Compromissos; o grupo da visão escolhida aparece sempre aberto.
    grupos_abertos: [bool; 2],
    selecionado: Option<String>,
    rolagem: usize,
    /// Trabalhos com pedido de conversa em andamento na porta.
    abrindo: Vec<String>,
    aviso: Option<Aviso>,
    contagens: [usize; TOTAL_VISOES],
    atrasados: [bool; TOTAL_VISOES],
    linhas: Vec<Linha>,
    respostas: Respostas,
    /// Trabalho escolhido e visão em que ele estava, para o trabalhador da porta.
    selecoes: Option<Sender<(String, &'static str)>>,
}

impl Default for Trabalhos {
    fn default() -> Self {
        if cfg!(test) {
            // A fila da estação de quem roda a suíte não entra na tela dos testes.
            Self::novo(None, None)
        } else {
            Self::do_ambiente(std::env::var_os)
        }
    }
}

impl Trabalhos {
    fn do_ambiente(ler: impl Fn(&'static str) -> Option<OsString>) -> Self {
        let ler = |chave| ler(chave).filter(|valor| !valor.is_empty());
        Self::novo(
            ler(FILA_ENV).map(PathBuf::from),
            ler(PYTHON_ENV)
                .zip(ler(PORTA_ENV))
                .map(|(python, programa)| Porta { python, programa }),
        )
    }

    fn novo(arquivo: Option<PathBuf>, porta: Option<Porta>) -> Self {
        Self {
            arquivo,
            porta,
            consulta: None,
            assinatura: None,
            leitura: None,
            hub: EstadoHub::SemLeitura,
            atraso_minutos: None,
            vinculos: HashMap::new(),
            titulos: HashMap::new(),
            visao: 0,
            grupos_abertos: [true, false],
            selecionado: None,
            rolagem: 0,
            abrindo: Vec::new(),
            aviso: None,
            contagens: [0; TOTAL_VISOES],
            atrasados: [false; TOTAL_VISOES],
            linhas: Vec::new(),
            respostas: Respostas::default(),
            selecoes: None,
        }
    }

    /// Recurso ligado com a fila dada, sem arquivo a reler nem porta.
    #[cfg(test)]
    pub(super) fn para_teste(fila: &str, snapshot: Option<&ClientShellSnapshot>) -> Self {
        let mut trabalhos = Self::novo(Some(PathBuf::new()), None);
        trabalhos.leitura = interpretar(fila);
        let relogio = trabalhos
            .leitura
            .as_ref()
            .and_then(|leitura| leitura.lido_em)
            .unwrap_or(0);
        trabalhos.vincular(snapshot);
        trabalhos.avaliar_hub(relogio);
        trabalhos.recalcular();
        trabalhos
    }

    pub(super) fn ligado(&self) -> bool {
        self.arquivo.is_some()
    }

    /// O que o desenho recebe: nada quando a estação não ofereceu a fila.
    pub(super) fn visivel(&self) -> Option<&Self> {
        self.ligado().then_some(self)
    }

    /// Título da atividade da pasta anotada, para a lista de pastas.
    pub(super) fn titulo_do_espaco(&self, espaco: &str) -> Option<&str> {
        self.titulos.get(espaco).map(String::as_str)
    }

    /// Sem sessão ou com acesso recusado, nada do que foi lido antes aparece.
    fn itens(&self) -> &[Item] {
        match (&self.leitura, self.hub) {
            (Some(leitura), EstadoHub::Atual | EstadoHub::Desatualizado) => &leitura.itens,
            _ => &[],
        }
    }

    fn aceita(&self, filtro: Filtro, item: &Item) -> bool {
        match filtro {
            Filtro::Aguardando => self
                .vinculos
                .get(&item.id)
                .is_some_and(|vinculo| vinculo.conversa == Some(Conversa::Aguardando)),
            Filtro::Entrada => item.novo,
            Filtro::Situacao(situacao) => item.situacao == situacao,
            Filtro::Atividades => !item.compromisso,
            Filtro::Compromissos => item.compromisso,
            Filtro::Tipo(tipo) => item.tipo == tipo,
        }
    }

    /// Trabalho da fila em vigor com este identificador.
    fn item(&self, id: &str) -> Option<&Item> {
        self.itens().iter().find(|item| item.id == id)
    }

    fn grupo_aberto(&self, grupo: Grupo) -> bool {
        grupo
            .recolhivel()
            .is_none_or(|n| self.grupos_abertos[n] || VISOES[self.visao].grupo == grupo)
    }

    /// Chamado a cada tique do cliente, fora do desenho. Devolve verdadeiro quando a tela muda.
    fn atualizar(
        &mut self,
        agora: Instant,
        relogio: i64,
        snapshot: Option<&ClientShellSnapshot>,
    ) -> bool {
        if !self.ligado() {
            return false;
        }
        let respondeu = self.receber_respostas();
        if self
            .consulta
            .is_some_and(|ultima| agora.saturating_duration_since(ultima) < INTERVALO)
        {
            return respondeu;
        }
        self.consulta = Some(agora);
        let leu = self.ler_arquivo();
        let vinculou = self.vincular(snapshot);
        let avaliou = self.avaliar_hub(relogio);
        if leu || vinculou || avaliou {
            self.recalcular();
        }
        respondeu || leu || vinculou || avaliou
    }

    /// Arquivo ausente, ilegível, grande demais ou fora do formato mantém a última leitura boa.
    fn ler_arquivo(&mut self) -> bool {
        let Some(arquivo) = self.arquivo.as_ref() else {
            return false;
        };
        let Ok(dados) = std::fs::metadata(arquivo) else {
            return false;
        };
        // Só arquivo comum: abrir um FIFO deixado no caminho pararia o terminal à espera de dados.
        if !dados.is_file() || dados.len() > LIMITE_ARQUIVO {
            return false;
        }
        let assinatura = (dados.len(), dados.modified().ok());
        if self.assinatura == Some(assinatura) {
            return false;
        }
        let mut texto = String::new();
        let lido = std::fs::File::open(arquivo)
            .and_then(|aberto| aberto.take(LIMITE_ARQUIVO + 1).read_to_string(&mut texto));
        if lido.is_err() || texto.len() as u64 > LIMITE_ARQUIVO {
            return false;
        }
        self.assinatura = Some(assinatura);
        let Some(leitura) = interpretar(&texto) else {
            return false;
        };
        if self.leitura.as_ref() == Some(&leitura) {
            return false;
        }
        self.leitura = Some(leitura);
        true
    }

    /// Pastas anotadas com um trabalho: a pasta de cada um e o estado das conversas dela.
    fn vincular(&mut self, snapshot: Option<&ClientShellSnapshot>) -> bool {
        let mut vinculos = HashMap::new();
        if let Some(snapshot) = snapshot {
            for espaco in &snapshot.workspaces {
                let Some(item) = espaco
                    .tokens
                    .iter()
                    .find(|(chave, _)| chave == CHAVE_ITEM)
                    .map(|(_, valor)| valor.as_str())
                    .filter(|valor| id_seguro(valor))
                else {
                    continue;
                };
                let mut conversa = None;
                for aba in snapshot
                    .tabs
                    .iter()
                    .filter(|aba| aba.workspace_id == espaco.workspace_id)
                {
                    match aba.agent_status {
                        AgentStatus::Blocked | AgentStatus::Done => {
                            conversa = Some(Conversa::Aguardando);
                            break;
                        }
                        AgentStatus::Working => conversa = Some(Conversa::Trabalhando),
                        AgentStatus::Idle | AgentStatus::Unknown => {}
                    }
                }
                vinculos.entry(item.to_owned()).or_insert(Vinculo {
                    espaco: espaco.workspace_id.clone(),
                    conversa,
                });
            }
        }
        if vinculos == self.vinculos {
            return false;
        }
        self.vinculos = vinculos;
        true
    }

    fn avaliar_hub(&mut self, relogio: i64) -> bool {
        let (hub, idade) = match self.leitura.as_ref() {
            None => (EstadoHub::SemLeitura, None),
            Some(leitura) => {
                let idade = leitura.lido_em.map(|lido| (relogio - lido).max(0));
                let vencida = idade.is_none_or(|idade| idade > VALIDADE_SEGUNDOS);
                match leitura.estado {
                    EstadoHub::Atual if vencida => (EstadoHub::Desatualizado, idade),
                    estado => (estado, idade),
                }
            }
        };
        let atraso_minutos = idade
            .filter(|idade| hub == EstadoHub::Desatualizado && *idade >= VALIDADE_SEGUNDOS)
            .map(|idade| (idade + 30) / 60);
        if (hub, atraso_minutos) == (self.hub, self.atraso_minutos) {
            return false;
        }
        self.hub = hub;
        self.atraso_minutos = atraso_minutos;
        true
    }

    /// Contagens das visões, títulos das pastas anotadas e linhas da fila da visão escolhida,
    /// agrupadas por situação. Fica pronto aqui para o desenho só ler.
    fn recalcular(&mut self) {
        let mut contagens = [0; TOTAL_VISOES];
        let mut atrasados = [false; TOTAL_VISOES];
        let mut na_visao = Vec::new();
        let mut titulos = HashMap::new();
        for (indice, item) in self.itens().iter().enumerate() {
            for (n, visao) in VISOES.iter().enumerate() {
                if self.aceita(visao.filtro, item) {
                    contagens[n] += 1;
                    atrasados[n] |= item.situacao == Situacao::Atrasada;
                    if n == self.visao {
                        na_visao.push(indice);
                    }
                }
            }
            if let Some(vinculo) = self.vinculos.get(&item.id) {
                titulos.insert(vinculo.espaco.clone(), item.titulo.clone());
            }
        }
        let mut linhas = Vec::new();
        for situacao in Situacao::TODAS {
            let grupo = na_visao
                .iter()
                .copied()
                .filter(|indice| self.itens()[*indice].situacao == situacao)
                .collect::<Vec<_>>();
            if grupo.is_empty() {
                continue;
            }
            if !linhas.is_empty() {
                linhas.push(Linha::Vazia);
            }
            linhas.push(Linha::Grupo(situacao, grupo.len()));
            for indice in grupo {
                linhas.push(Linha::Titulo(indice));
                linhas.push(Linha::Detalhe(indice));
                if self.selecionado.as_deref() == Some(self.itens()[indice].id.as_str()) {
                    linhas.push(Linha::Acao(indice));
                }
            }
        }
        self.contagens = contagens;
        self.atrasados = atrasados;
        self.titulos = titulos;
        self.linhas = linhas;
    }

    fn receber_respostas(&mut self) -> bool {
        let mut mudou = false;
        let recebidas = std::mem::take(&mut *trancar(&self.respostas));
        for resposta in recebidas {
            if let Some(item) = resposta.conversa.as_ref() {
                self.abrindo.retain(|outro| outro != item);
                mudou = true;
            }
            let aviso = match resposta.resultado {
                Ok(None) => continue,
                Ok(Some(texto)) => Aviso { texto, erro: false },
                Err(texto) => Aviso { texto, erro: true },
            };
            self.aviso = Some(aviso);
            mudou = true;
        }
        mudou
    }

    fn escolher_visao(&mut self, n: usize) {
        if n < VISOES.len() {
            self.visao = n;
            self.rolagem = 0;
            self.recalcular();
        }
    }

    fn alternar_grupo(&mut self, n: usize) {
        if let Some(aberto) = self.grupos_abertos.get_mut(n) {
            *aberto = !*aberto;
        }
    }

    fn rolar(&mut self, linhas: isize, maxima: usize) {
        self.rolagem = self
            .rolagem
            .min(maxima)
            .saturating_add_signed(linhas)
            .min(maxima);
    }

    /// Marca o trabalho, se ele ainda está na fila, e devolve o identificador e a pasta da
    /// atividade, se já houver.
    fn marcar(&mut self, id: &str) -> Option<(String, Option<String>)> {
        let id = self.item(id)?.id.clone();
        let espaco = self.vinculos.get(&id).map(|v| v.espaco.clone());
        self.aviso = None;
        self.selecionado = Some(id.clone());
        self.recalcular();
        Some((id, espaco))
    }

    /// Leva a escolha à estação. Um só trabalhador atende os pedidos, em ordem, e cliques em
    /// sequência viram um pedido: só a última escolha interessa.
    fn pedir_selecao(&mut self, item: &str) {
        let Some(porta) = self.porta.clone() else {
            return;
        };
        if self.selecoes.is_none() {
            let (pedidos, recebidos) = channel::<(String, &'static str)>();
            let respostas = Arc::clone(&self.respostas);
            // O laço termina quando o terminal fecha e o lado de envio some.
            std::thread::spawn(move || {
                while let Ok(mut pedido) = recebidos.recv() {
                    while let Ok(mais_novo) = recebidos.try_recv() {
                        pedido = mais_novo;
                    }
                    let (trabalho, visao) = pedido;
                    let resultado = selecionar_na_porta(&trabalho, visao, |argumentos| {
                        chamar_porta(&porta, argumentos, ESPERA_SELECAO)
                    });
                    trancar(&respostas).push(Resposta {
                        conversa: None,
                        resultado,
                    });
                }
            });
            self.selecoes = Some(pedidos);
        }
        let pedido = (item.to_owned(), VISOES[self.visao].id);
        let entregue = self
            .selecoes
            .as_ref()
            .is_some_and(|pedidos| pedidos.send(pedido).is_ok());
        if !entregue {
            self.selecoes = None;
        }
    }

    fn abrir_conversa(&mut self, id: &str) {
        let Some(id) = self.item(id).map(|item| item.id.clone()) else {
            return;
        };
        if self.abrindo.contains(&id) {
            return;
        }
        let Some(porta) = self.porta.clone() else {
            self.aviso = Some(Aviso {
                texto: "A porta das conversas não foi informada nesta sessão.".into(),
                erro: true,
            });
            return;
        };
        self.aviso = None;
        self.abrindo.push(id.clone());
        let respostas = Arc::clone(&self.respostas);
        std::thread::spawn(move || {
            let argumentos = ["chat".to_owned(), format!("--item={id}")];
            let resultado = executar(&porta, &argumentos, ESPERA_CONVERSA);
            trancar(&respostas).push(Resposta {
                conversa: Some(id),
                resultado,
            });
        });
    }

    fn rotulo_hub(&self) -> String {
        let rotulo = self.hub.rotulo();
        match self.atraso_minutos {
            Some(minutos) if minutos < 90 => format!("● {rotulo} · há {minutos} min"),
            Some(minutos) => format!("● {rotulo} · há {} h", (minutos + 30) / 60),
            None => format!("● {rotulo}"),
        }
    }

    fn resumo(&self) -> String {
        let abertos = self.contagens[self.visao];
        let atrasados = self
            .linhas
            .iter()
            .find_map(|linha| match linha {
                Linha::Grupo(Situacao::Atrasada, quantos) => Some(*quantos),
                _ => None,
            })
            .unwrap_or(0);
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut resumo = format!("{abertos} aberto{}", plural(abertos));
        if atrasados > 0 {
            resumo.push_str(&format!(" · {atrasados} atrasado{}", plural(atrasados)));
        }
        resumo
    }

    fn vazio(&self) -> &'static str {
        match self.hub {
            EstadoHub::SemLeitura => "Lendo o Hub…",
            EstadoHub::SemSessao | EstadoHub::Recusado => "",
            EstadoHub::Atual | EstadoHub::Desatualizado if self.visao == 0 => {
                "Nenhuma conversa está aguardando você."
            }
            EstadoHub::Atual | EstadoHub::Desatualizado => "Nada aberto nesta visão.",
        }
    }
}

/// Uma chamada à porta da estação, com prazo; a resposta é uma linha de JSON.
fn executar(
    porta: &Porta,
    argumentos: &[String],
    limite: Duration,
) -> Result<Option<String>, String> {
    let (saida, sucesso) = chamar_porta(porta, argumentos, limite)?;
    interpretar_resposta(&saida, sucesso)
}

/// Roda a porta e devolve o que ela escreveu e se terminou bem.
fn chamar_porta(
    porta: &Porta,
    argumentos: &[String],
    limite: Duration,
) -> Result<(String, bool), String> {
    let mut filho = Command::new(&porta.python)
        .arg(&porta.programa)
        .args(argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "A porta das conversas não pôde ser iniciada.".to_owned())?;
    let inicio = Instant::now();
    let sucesso = loop {
        match filho.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if inicio.elapsed() < limite => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return Err("A porta das conversas não respondeu a tempo.".into());
            }
        }
    };
    // Em bytes: no Windows a porta pode escrever os acentos fora de UTF-8, e a linha ainda
    // precisa ser lida.
    let mut saida = Vec::new();
    if let Some(stdout) = filho.stdout.take() {
        let _ = stdout.take(64 * 1024).read_to_end(&mut saida);
    }
    Ok((String::from_utf8_lossy(&saida).into_owned(), sucesso))
}

/// Escolha de um trabalho sem pasta ligada pela anotação. O terminal perde as anotações ao
/// restaurar a sessão e o registro das pastas fica na estação: `abrir` procura a pasta da
/// atividade lá, refaz a anotação e dá o foco. Só quando não há pasta a escolha é gravada para
/// a conversa em foco.
fn selecionar_na_porta(
    item: &str,
    visao: &str,
    mut chamar: impl FnMut(&[String]) -> Result<(String, bool), String>,
) -> Result<Option<String>, String> {
    let (saida, sucesso) = chamar(&["abrir".to_owned(), format!("--item={item}")])?;
    if pasta_aberta(&saida, sucesso)? {
        return Ok(None);
    }
    let (saida, sucesso) = chamar(&[
        "selecionar".to_owned(),
        format!("--item={item}"),
        format!("--visao={visao}"),
    ])?;
    interpretar_resposta(&saida, sucesso)
}

/// Resposta de `abrir`: verdadeiro quando a estação achou a pasta da atividade.
fn pasta_aberta(saida: &str, sucesso: bool) -> Result<bool, String> {
    interpretar_resposta(saida, sucesso)?;
    let valor = ultima_linha(saida);
    Ok(campo(valor.as_ref(), "espaco").is_some())
}

fn campo<'a>(valor: Option<&'a serde_json::Value>, chave: &str) -> Option<&'a str> {
    valor?.get(chave)?.as_str()
}

/// A resposta da porta é a última linha não vazia do que ela escreveu.
fn ultima_linha(saida: &str) -> Option<serde_json::Value> {
    saida
        .lines()
        .rev()
        .find(|linha| !linha.trim().is_empty())
        .and_then(|linha| serde_json::from_str(linha).ok())
}

/// `Err` traz o texto de erro da porta; `Ok(Some)` um aviso sobre a conversa aberta.
fn interpretar_resposta(saida: &str, sucesso: bool) -> Result<Option<String>, String> {
    let valor = ultima_linha(saida);
    let valor = valor.as_ref();
    match campo(valor, "erro") {
        Some("terminal") => Err(match campo(valor, "codigo") {
            Some("sem-terminal") => "O terminal do Pretorian não foi encontrado.".into(),
            Some("sem-foco") => "Nenhuma pasta está em foco no terminal.".into(),
            Some("ilegivel") => "O terminal respondeu de forma ilegível.".into(),
            Some(codigo) => {
                let codigo = texto_curto(codigo, 40);
                format!("O terminal recusou o pedido ({codigo}).")
            }
            None => "O terminal recusou o pedido.".into(),
        }),
        Some(erro) => Err(texto_curto(erro, 160)),
        None if !sucesso || valor.is_none() => {
            Err("A porta das conversas não respondeu como esperado.".into())
        }
        None => Ok(match campo(valor, "pedido") {
            Some("sem-instrucao") => {
                Some("A conversa abriu, mas o pedido inicial não chegou ao agente.".into())
            }
            Some("sem-painel") => Some("A conversa abriu, mas sem painel para o pedido.".into()),
            _ => None,
        }),
    }
}

fn quebrar(texto: &str, largura: u16) -> Vec<String> {
    let mut linhas = vec![String::new()];
    for palavra in texto.split_whitespace() {
        let atual = linhas.last_mut().expect("sempre há uma linha");
        if !atual.is_empty() && display_width(atual) + 1 + display_width(palavra) > largura {
            linhas.push(palavra.to_owned());
        } else {
            if !atual.is_empty() {
                atual.push(' ');
            }
            atual.push_str(palavra);
        }
    }
    linhas
}

fn alvo<T: Clone>(alvos: &[(Rect, T)], ponto: (u16, u16)) -> Option<T> {
    alvos
        .iter()
        .find(|(area, _)| super::contains(*area, ponto))
        .map(|(_, valor)| valor.clone())
}

/// Seção "Trabalhos" da barra lateral: as visões do Hub com as contagens, sem linha divisória.
/// Devolve a área que sobra para as ações e as pastas.
pub(super) fn desenhar_secao(
    buffer: &mut Buffer,
    area: Rect,
    trabalhos: &Trabalhos,
    palette: &Palette,
    cliques: &mut CliquesSecao,
) -> Rect {
    let altura = area.height.saturating_sub(PASTAS_MINIMAS);
    if area.width < 12 || altura < 3 {
        return area;
    }
    // A última linha da seção fica em branco: é ela que separa as visões das pastas.
    let fim = area.y + altura - 1;
    let largura = area.width;
    let direita = Rect {
        width: largura - 1,
        ..area
    };
    let discreto = Style::default().fg(palette.overlay0);
    put_text(
        buffer,
        area.x,
        area.y,
        largura,
        " Trabalhos",
        Style::default()
            .fg(palette.text)
            .add_modifier(Modifier::BOLD),
    );
    put_right_text(
        buffer,
        direita,
        area.y,
        "●",
        Style::default().fg(trabalhos.hub.cor(palette)),
    );
    let mut y = area.y + 1;
    for (n, visao) in VISOES.iter().enumerate() {
        let aberto = trabalhos.grupo_aberto(visao.grupo);
        let primeira = n == 0 || VISOES[n - 1].grupo != visao.grupo;
        if let Some(grupo) = visao.grupo.recolhivel().filter(|_| primeira) {
            if y >= fim {
                break;
            }
            let conta = trabalhos.contagens[n].to_string();
            put_text(
                buffer,
                area.x + 1,
                y,
                1,
                if aberto { "▾" } else { "▸" },
                discreto,
            );
            put_text(
                buffer,
                area.x + 3,
                y,
                largura.saturating_sub(5 + display_width(&conta)),
                visao.grupo.titulo(),
                discreto.add_modifier(Modifier::BOLD),
            );
            put_right_text(buffer, direita, y, &conta, discreto);
            cliques
                .grupos
                .push((Rect::new(area.x, y, largura, 1), grupo));
            y += 1;
        }
        if !aberto {
            continue;
        }
        if y >= fim {
            break;
        }
        let linha = Rect::new(area.x, y, largura, 1);
        let ativa = n == trabalhos.visao;
        let conta = trabalhos.contagens[n];
        // Sobre o fundo da visão escolhida, o tom mais apagado perde leitura no tema escuro.
        let apagado = if ativa {
            palette.subtext0
        } else {
            palette.overlay0
        };
        let cor_conta = match visao.filtro {
            Filtro::Aguardando if conta > 0 => palette.yellow,
            Filtro::Entrada if conta > 0 => palette.text,
            Filtro::Aguardando | Filtro::Entrada | Filtro::Situacao(Situacao::Hoje) => apagado,
            _ if trabalhos.atrasados[n] => palette.red,
            _ => apagado,
        };
        let conta = conta.to_string();
        let rotulo = if ativa {
            buffer.set_style(linha, Style::default().bg(palette.selection_bg));
            put_text(
                buffer,
                area.x,
                y,
                1,
                "▌",
                Style::default().fg(palette.accent),
            );
            Style::default()
                .fg(palette.text)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.subtext0)
        };
        put_text(
            buffer,
            area.x + 3,
            y,
            largura.saturating_sub(5 + display_width(&conta)),
            visao.rotulo,
            rotulo,
        );
        put_right_text(buffer, direita, y, &conta, Style::default().fg(cor_conta));
        cliques.visoes.push((linha, n));
        y += 1;
    }
    let usado = y - area.y + 1;
    Rect::new(area.x, area.y + usado, area.width, area.height - usado)
}

/// Fila da visão escolhida na barra de apoio: cabeçalho, avisos e os trabalhos agrupados por
/// situação. A primeira linha da área é a navegação da barra, desenhada por quem chama. As
/// áreas se separam pelo tom do fundo, sem linha divisória.
pub(super) fn desenhar_fila(
    buffer: &mut Buffer,
    area: Rect,
    trabalhos: &Trabalhos,
    palette: &Palette,
) -> Option<CliquesFila> {
    if area.width < 24 || area.height < 8 {
        return None;
    }
    let base = Style::default().fg(palette.text).bg(palette.sidebar_bg);
    buffer.set_style(area, base);
    let mut cliques = CliquesFila::default();
    let x = area.x + 2;
    let largura = area.width - 3;
    let texto = Rect::new(x, area.y, largura, area.height);
    let discreto = base.fg(palette.overlay0);
    let suave = base.fg(palette.subtext0).add_modifier(Modifier::ITALIC);
    let visao = &VISOES[trabalhos.visao];
    let rodape = area.bottom() - 1;
    let mut y = area.y + 2;
    put_text(
        buffer,
        x,
        y,
        largura,
        visao.grupo.titulo_maiusculo(),
        discreto.add_modifier(Modifier::BOLD),
    );
    put_right_text(
        buffer,
        texto,
        y,
        &trabalhos.rotulo_hub(),
        base.fg(trabalhos.hub.cor(palette)),
    );
    y += 1;
    put_text(
        buffer,
        x,
        y,
        largura,
        visao.rotulo,
        base.add_modifier(Modifier::BOLD),
    );
    put_right_text(buffer, texto, y, &trabalhos.resumo(), discreto);
    y += 2;

    let mut avisos = Vec::new();
    if let Some(aviso) = &trabalhos.aviso {
        let estilo = if aviso.erro {
            base.fg(palette.red)
        } else {
            suave
        };
        avisos.push((aviso.texto.as_str(), estilo));
    }
    if let Some(aviso) = trabalhos.hub.aviso() {
        avisos.push((aviso, suave));
    }
    if !trabalhos.itens().is_empty()
        && trabalhos
            .leitura
            .as_ref()
            .is_some_and(|leitura| leitura.incompleto)
    {
        avisos.push((
            "O Hub tem mais trabalhos abertos do que cabem nesta lista; os mais próximos \
             aparecem primeiro.",
            suave,
        ));
    }
    for (aviso, estilo) in &avisos {
        for linha in quebrar(aviso, largura).iter().take(3) {
            if y + 1 >= rodape {
                break;
            }
            put_text(buffer, x, y, largura, linha, *estilo);
            y += 1;
        }
    }
    if !avisos.is_empty() && y + 1 < rodape {
        y += 1;
    }

    let altura = usize::from(rodape.saturating_sub(y));
    if trabalhos.linhas.is_empty() || altura == 0 {
        put_text(buffer, x, y, largura, trabalhos.vazio(), suave);
        return Some(cliques);
    }
    let maxima = trabalhos.linhas.len().saturating_sub(altura);
    let inicio = trabalhos.rolagem.min(maxima);
    cliques.pagina = altura;
    cliques.rolagem_maxima = maxima;
    let itens = trabalhos.itens();
    for (linha, y) in trabalhos.linhas.iter().skip(inicio).zip(y..rodape) {
        let indice = match *linha {
            Linha::Vazia => continue,
            Linha::Grupo(situacao, quantos) => {
                put_text(
                    buffer,
                    x,
                    y,
                    largura,
                    &format!("{} · {quantos}", situacao.rotulo()),
                    base.fg(situacao.cor(palette)).add_modifier(Modifier::BOLD),
                );
                continue;
            }
            Linha::Titulo(indice) | Linha::Detalhe(indice) | Linha::Acao(indice) => indice,
        };
        let Some(item) = itens.get(indice) else {
            continue;
        };
        let faixa = Rect::new(area.x + 1, y, area.width - 1, 1);
        let marcado = trabalhos.selecionado.as_deref() == Some(item.id.as_str());
        let fundo = if marcado {
            buffer.set_style(faixa, Style::default().bg(palette.active_row_bg));
            put_text(
                buffer,
                faixa.x,
                y,
                1,
                "▌",
                Style::default().fg(palette.accent),
            );
            palette.active_row_bg
        } else {
            palette.sidebar_bg
        };
        let abrindo = trabalhos.abrindo.contains(&item.id);
        let vinculo = trabalhos.vinculos.get(&item.id);
        match *linha {
            Linha::Titulo(_) => {
                let data = display_width(&item.rotulo_data);
                let titulo = usize::from(largura.saturating_sub(data + u16::from(data > 0)));
                put_text(
                    buffer,
                    x,
                    y,
                    largura,
                    &crate::ui::truncate_end(&item.titulo, titulo),
                    if marcado {
                        Style::default().add_modifier(Modifier::BOLD)
                    } else {
                        Style::default()
                    },
                );
                put_right_text(
                    buffer,
                    texto,
                    y,
                    &item.rotulo_data,
                    Style::default()
                        .fg(item.situacao.cor(palette))
                        .add_modifier(Modifier::BOLD),
                );
                cliques.linhas.push((faixa, item.id.clone()));
            }
            Linha::Detalhe(_) => {
                let (estado, cor) = match vinculo.and_then(|vinculo| vinculo.conversa) {
                    _ if abrindo => ("abrindo a conversa…", palette.subtext0),
                    Some(Conversa::Aguardando) => ("◆ aguardando você", palette.yellow),
                    Some(Conversa::Trabalhando) => ("● agente trabalhando", palette.green),
                    None => ("", palette.overlay0),
                };
                let ocupado = display_width(estado);
                let detalhe = if item.cliente.is_empty() {
                    item.tipo.rotulo().to_owned()
                } else {
                    format!("{} · {}", item.tipo.rotulo(), item.cliente)
                };
                put_text(
                    buffer,
                    x,
                    y,
                    largura,
                    &crate::ui::truncate_end(
                        &detalhe,
                        usize::from(largura.saturating_sub(ocupado + u16::from(ocupado > 0))),
                    ),
                    Style::default().fg(palette.overlay0),
                );
                put_right_text(buffer, texto, y, estado, Style::default().fg(cor));
                cliques.linhas.push((faixa, item.id.clone()));
            }
            Linha::Acao(_) if abrindo => {
                put_text(
                    buffer,
                    x,
                    y,
                    largura,
                    "Abrindo a conversa…",
                    Style::default().fg(palette.subtext0),
                );
            }
            Linha::Acao(_) => {
                let rotulo = if vinculo.is_some() {
                    " + chat "
                } else {
                    " Abrir conversa "
                };
                let botao = Rect::new(x, y, display_width(rotulo).min(largura), 1);
                put_text(
                    buffer,
                    x,
                    y,
                    botao.width,
                    rotulo,
                    Style::default()
                        .fg(fundo)
                        .bg(palette.accent)
                        .add_modifier(Modifier::BOLD),
                );
                cliques.conversa = Some((botao, item.id.clone()));
            }
            Linha::Vazia | Linha::Grupo(..) => {}
        }
    }
    if maxima > 0 {
        let indice = format!(
            "‹ {}/{} ›",
            inicio.div_ceil(altura) + 1,
            trabalhos.linhas.len().div_ceil(altura)
        );
        let largura_indice = display_width(&indice);
        let x_indice = texto.right().saturating_sub(largura_indice);
        put_text(buffer, x_indice, rodape, largura_indice, &indice, discreto);
        if inicio > 0 {
            cliques.anterior = Rect::new(x_indice, rodape, 2, 1);
        }
        if inicio < maxima {
            cliques.proxima = Rect::new(x_indice + largura_indice - 2, rodape, 2, 1);
        }
    }
    Some(cliques)
}

impl ClientShellState {
    pub(crate) fn tick_trabalhos(&mut self, now: Instant) -> bool {
        if !self.trabalhos.ligado() {
            return false;
        }
        let relogio = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .and_then(|decorrido| i64::try_from(decorrido.as_secs()).ok())
            .unwrap_or(0);
        self.trabalhos
            .atualizar(now, relogio, self.snapshot.as_deref())
    }

    /// A pasta da atividade recebe o foco quando já existe, como na tela web. Sem pasta ligada
    /// pela anotação, a estação decide: foca a pasta que ela conhece ou grava a escolha para a
    /// conversa em foco.
    fn escolher_trabalho(&mut self, id: &str, outcome: &mut ClientShellInput) {
        let Some((id, espaco)) = self.trabalhos.marcar(id) else {
            return;
        };
        match espaco {
            Some(workspace_id) => self.push_endpoint_method(
                crate::api::schema::Method::WorkspaceFocus(crate::api::schema::WorkspaceTarget {
                    workspace_id,
                }),
                outcome,
            ),
            None => self.trabalhos.pedir_selecao(&id),
        }
    }

    /// Cliques na seção da barra lateral e na fila da barra de apoio. Devolve verdadeiro quando
    /// o evento foi dos trabalhos.
    pub(super) fn tratar_mouse_trabalhos(
        &mut self,
        mouse: crossterm::event::MouseEvent,
        outcome: &mut ClientShellInput,
    ) -> bool {
        use crossterm::event::{MouseButton, MouseEventKind};
        if !self.trabalhos.ligado() {
            return false;
        }
        let ponto = (mouse.column, mouse.row);
        if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
            if let Some(n) = alvo(&self.hits.trabalhos_secao.visoes, ponto) {
                self.trabalhos.escolher_visao(n);
                self.mostrar_trabalhos(outcome);
                return true;
            }
            if let Some(n) = alvo(&self.hits.trabalhos_secao.grupos, ponto) {
                self.trabalhos.alternar_grupo(n);
                outcome.repaint = true;
                return true;
            }
        }
        // A primeira linha da barra de apoio é a navegação dela, tratada pelo arranjo.
        if self.arranjo.conteudo != super::arranjo::ConteudoApoio::Trabalhos
            || !super::contains(self.hits.apoio_area, ponto)
            || mouse.row == self.hits.apoio_area.y
        {
            return false;
        }
        let fila = &self.hits.trabalhos_fila;
        let conversa = fila
            .conversa
            .as_ref()
            .filter(|(area, _)| super::contains(*area, ponto))
            .map(|(_, id)| id.clone());
        let linha = alvo(&fila.linhas, ponto);
        let anterior = super::contains(fila.anterior, ponto);
        let proxima = super::contains(fila.proxima, ponto);
        let pagina = isize::try_from(fila.pagina).unwrap_or(isize::MAX);
        let maxima = fila.rolagem_maxima;
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(id) = conversa {
                    self.trabalhos.abrir_conversa(&id);
                } else if let Some(id) = linha {
                    self.escolher_trabalho(&id, outcome);
                } else if anterior {
                    self.trabalhos.rolar(-pagina, maxima);
                } else if proxima {
                    self.trabalhos.rolar(pagina, maxima);
                }
            }
            MouseEventKind::ScrollUp => self.trabalhos.rolar(-3, maxima),
            MouseEventKind::ScrollDown => self.trabalhos.rolar(3, maxima),
            MouseEventKind::Moved => return false,
            _ => {}
        }
        outcome.repaint = true;
        true
    }
}

#[cfg(test)]
pub(super) const FILA_DE_TESTE: &str = r#"{"versao":1,"dono":"u1","lidoEm":"2026-12-19T12:00:00Z","estado":"atual","incompleto":false,"itens":[
{"id":"p1","tipo":"prazo","grupo":"atividades","titulo":"Contestação","cliente":"Maria Souza","processo":"","data":"2026-12-18","rotuloData":"fatal 18/12","situacao":"atrasada","novo":false,"prioridade":null},
{"id":"t1","tipo":"tarefa","grupo":"atividades","titulo":"Montar pasta de provas","cliente":"","data":"2026-12-17","rotuloData":"17/12","situacao":"atrasada","novo":false},
{"id":"p2","tipo":"prazo","grupo":"atividades","titulo":"Recurso inominado","cliente":"João Lima","data":"2026-12-19","rotuloData":"fatal 19/12","situacao":"hoje","novo":true},
{"id":"r1","tipo":"reuniao","grupo":"compromissos","titulo":"Reunião de alinhamento","cliente":"Ana Reis","data":"2026-12-19","hora":"15:30","rotuloData":"19/12 15:30","situacao":"hoje","novo":true},
{"id":"a1","tipo":"acompanhamento","grupo":"atividades","titulo":"Aguardar decisão do INSS","cliente":"José Dias","data":"2026-12-23","rotuloData":"23/12","situacao":"semana","novo":false},
{"id":"e1","tipo":"pericia","grupo":"compromissos","titulo":"Perícia judicial","cliente":"","data":null,"rotuloData":"","situacao":"sem_prazo","novo":false}
]}"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn texto(buffer: &Buffer) -> String {
        let mut tela = String::new();
        for y in buffer.area.y..buffer.area.bottom() {
            for x in buffer.area.x..buffer.area.right() {
                tela.push_str(buffer[(x, y)].symbol());
            }
            tela.push('\n');
        }
        tela
    }

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let processo = std::process::id();
        let agora = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let sufixo = agora.map_or(0, |decorrido| decorrido.as_nanos());
        let nome = format!("pretorian-trabalhos-{nome}-{processo}-{sufixo}");
        let pasta = std::env::temp_dir().join(nome);
        std::fs::create_dir(&pasta).unwrap();
        pasta
    }

    fn pasta_da_atividade(item: &str, estado: AgentStatus) -> ClientShellSnapshot {
        let mut snapshot = super::super::tests::snapshot();
        snapshot.workspaces[0].tokens = vec![(CHAVE_ITEM.into(), item.into())];
        snapshot.tabs[0].agent_status = estado;
        snapshot
    }

    #[test]
    fn sem_a_variavel_da_fila_o_recurso_fica_desligado() {
        let desligado = Trabalhos::do_ambiente(|_| None);
        assert!(!desligado.ligado());
        assert!(desligado.visivel().is_none());
        let vazia = Trabalhos::do_ambiente(|chave| (chave == FILA_ENV).then(OsString::new));
        assert!(!vazia.ligado());

        let mut ligado = Trabalhos::do_ambiente(|chave| {
            (chave == FILA_ENV).then(|| OsString::from("/estado/hub/fila.json"))
        });
        assert!(ligado.ligado());
        assert!(ligado.porta.is_none());
        // Sem a porta, pedir a conversa vira texto de erro; nada é executado.
        ligado.leitura = interpretar(FILA_DE_TESTE);
        ligado.avaliar_hub(0);
        ligado.abrir_conversa("p1");
        assert!(ligado.aviso.as_ref().is_some_and(|aviso| aviso.erro));
        assert!(ligado.abrindo.is_empty());

        let completo = Trabalhos::do_ambiente(|chave| Some(OsString::from(chave)));
        assert!(completo.porta.is_some());
    }

    #[test]
    fn leitura_ignora_item_fora_do_formato_e_recusa_versao_desconhecida() {
        let leitura = interpretar(FILA_DE_TESTE).unwrap();
        assert_eq!(leitura.estado, EstadoHub::Atual);
        assert_eq!(leitura.itens.len(), 6);
        assert_eq!(leitura.itens[0].tipo, Tipo::Prazo);
        assert_eq!(leitura.itens[5].situacao, Situacao::SemPrazo);
        assert_eq!(instante_unix("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(instante_unix("2026-13-01T00:00:00Z"), None);
        assert_eq!(leitura.lido_em, Some(1_797_681_600));

        let mista = r#"{"versao":1,"estado":"atual","itens":[
            {"id":"--opcao","tipo":"prazo","grupo":"atividades","situacao":"hoje"},
            {"id":"x1","tipo":"novidade","grupo":"atividades","situacao":"hoje"},
            {"id":"x2","tipo":"prazo","grupo":"outro","situacao":"hoje"},
            {"id":"x3","tipo":"prazo","grupo":"atividades","situacao":"hoje","titulo":"a\u0007b"}
        ]}"#;
        let leitura = interpretar(mista).unwrap();
        assert_eq!(leitura.itens.len(), 1);
        assert_eq!(leitura.itens[0].titulo, "ab");

        // Campo de tipo errado derruba só o item dele; o resto da fila continua.
        let torta = r#"{"versao":1,"estado":"atual","itens":[
            {"id":7,"tipo":"prazo","grupo":"atividades","situacao":"hoje"},
            {"id":"y1","tipo":"prazo","grupo":"atividades","situacao":"hoje","novo":null},
            {"id":"y2","tipo":"prazo","grupo":"atividades","situacao":"hoje","titulo":9},
            "solto",
            null,
            {"id":"y3","tipo":"tarefa","grupo":"atividades","situacao":"futura","titulo":"Fica"}
        ]}"#;
        let leitura = interpretar(torta).unwrap();
        assert_eq!(leitura.itens.len(), 1);
        assert_eq!(leitura.itens[0].id, "y3");
        assert_eq!(leitura.itens[0].titulo, "Fica");

        assert!(interpretar(r#"{"versao":2,"itens":[]}"#).is_none());
        assert!(interpretar(r#"{"versao":1}"#).is_none());
        assert!(interpretar("[]").is_none());
    }

    #[test]
    fn arquivo_invalido_ou_grande_demais_mantem_a_leitura_anterior() {
        let pasta = pasta_temporaria("leitura");
        let arquivo = pasta.join("fila.json");
        let mut trabalhos = Trabalhos::novo(Some(arquivo.clone()), None);
        let inicio = Instant::now();
        let relogio = instante_unix("2026-12-19T12:00:10Z").unwrap();

        // Sem arquivo ainda: recurso ligado, à espera da primeira leitura.
        assert!(!trabalhos.atualizar(inicio, relogio, None));
        assert_eq!(trabalhos.hub, EstadoHub::SemLeitura);

        std::fs::write(&arquivo, FILA_DE_TESTE).unwrap();
        // Menos de um segundo depois da última consulta, o arquivo não é lido.
        assert!(!trabalhos.atualizar(inicio + Duration::from_millis(500), relogio, None));
        assert!(trabalhos.atualizar(inicio + Duration::from_secs(2), relogio, None));
        assert_eq!(trabalhos.hub, EstadoHub::Atual);
        assert_eq!(trabalhos.contagens[4], 4);

        std::fs::write(&arquivo, "{ isto não é a fila").unwrap();
        assert!(!trabalhos.atualizar(inicio + Duration::from_secs(4), relogio, None));
        assert_eq!(trabalhos.itens().len(), 6);

        // Acima do limite da estação, o arquivo nem é aberto.
        {
            let grande = std::fs::File::create(&arquivo).unwrap();
            grande.set_len(LIMITE_ARQUIVO + 1).unwrap();
        }
        assert!(!trabalhos.atualizar(inicio + Duration::from_secs(6), relogio, None));
        assert_eq!(trabalhos.itens().len(), 6);

        std::fs::remove_file(&arquivo).unwrap();
        assert!(!trabalhos.atualizar(inicio + Duration::from_secs(8), relogio, None));
        assert_eq!(trabalhos.itens().len(), 6);

        // O que não é arquivo comum no caminho da fila também não é aberto.
        std::fs::create_dir(&arquivo).unwrap();
        assert!(!trabalhos.atualizar(inicio + Duration::from_secs(10), relogio, None));
        assert_eq!(trabalhos.itens().len(), 6);
        std::fs::remove_dir(&arquivo).unwrap();

        // Uma leitura nova e válida substitui a anterior, mesmo com mais de 2 MiB: o limite é
        // o da estação.
        let sem_sessao = r#"{"versao":1,"estado":"sem-sessao","lidoEm":null,"itens":[]}"#;
        let folga = " ".repeat(3 * 1024 * 1024);
        std::fs::write(&arquivo, format!("{sem_sessao}{folga}")).unwrap();
        assert!(trabalhos.atualizar(inicio + Duration::from_secs(12), relogio, None));
        assert_eq!(trabalhos.hub, EstadoHub::SemSessao);
        assert!(trabalhos.itens().is_empty());
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn leitura_vencida_deixa_de_valer_como_atual() {
        let mut trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, None);
        let lido = instante_unix("2026-12-19T12:00:00Z").unwrap();
        assert_eq!(trabalhos.hub, EstadoHub::Atual);
        assert!(!trabalhos.avaliar_hub(lido + 90));
        assert!(trabalhos.avaliar_hub(lido + 300));
        assert_eq!(trabalhos.hub, EstadoHub::Desatualizado);
        assert_eq!(trabalhos.rotulo_hub(), "● Hub sem resposta · há 5 min");
        // A última lista recebida continua na tela.
        assert_eq!(trabalhos.itens().len(), 6);
        assert!(trabalhos.avaliar_hub(lido + 4 * 3600));
        assert_eq!(trabalhos.rotulo_hub(), "● Hub sem resposta · há 4 h");
    }

    #[test]
    fn secao_lista_as_visoes_do_hub_com_as_contagens() {
        let palette = Palette::pretorian();
        let trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, None);
        let area = Rect::new(0, 0, 28, 30);
        let mut buffer = Buffer::empty(area);
        let mut cliques = CliquesSecao::default();
        let resto = desenhar_secao(&mut buffer, area, &trabalhos, &palette, &mut cliques);
        let tela = texto(&buffer);
        for esperado in [
            " Trabalhos                ●",
            "▌  Aguardando você        0",
            "   Entrada                2",
            "   Hoje                   2",
            "   Atrasadas              2",
            " ▾ Atividades             4",
            "   Todas                  4",
            "   Tarefas                1",
            "   Prazos                 2",
            "   Acompanhamentos        1",
            " ▸ Compromissos           2",
        ] {
            assert!(tela.contains(esperado), "{esperado}\n{tela}");
        }
        // Compromissos começa recolhido; as visões dele não ocupam linha.
        assert!(!tela.contains("Reuniões"));
        assert_eq!(cliques.visoes.len(), 8);
        assert_eq!(cliques.grupos.len(), 2);
        assert_eq!(resto, Rect::new(0, 12, 28, 18));
        // A visão escolhida tem fundo próprio; atraso aparece na cor de alerta.
        assert_eq!(buffer[(5, 1)].bg, palette.selection_bg);
        assert_eq!(buffer[(26, 4)].fg, palette.red);
        assert_eq!(buffer[(26, 3)].fg, palette.overlay0);
        // Superfície lisa: a seção não desenha linha divisória.
        assert!(!tela.contains('─') && !tela.contains('│'));
    }

    #[test]
    fn secao_abre_o_grupo_da_visao_escolhida_e_cede_espaco_as_pastas() {
        let palette = Palette::pretorian();
        let mut trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, None);
        trabalhos.escolher_visao(9);
        let area = Rect::new(0, 0, 28, 30);
        let mut buffer = Buffer::empty(area);
        let mut cliques = CliquesSecao::default();
        desenhar_secao(&mut buffer, area, &trabalhos, &palette, &mut cliques);
        let tela = texto(&buffer);
        assert!(tela.contains(" ▾ Compromissos           2"), "{tela}");
        assert!(tela.contains("▌  Reuniões               1"), "{tela}");
        trabalhos.alternar_grupo(0);
        assert!(!trabalhos.grupo_aberto(Grupo::Atividades));
        assert!(trabalhos.grupo_aberto(Grupo::Compromissos));

        // Barra baixa: a seção encolhe e as pastas mantêm o mínimo delas.
        let baixa = Rect::new(0, 0, 28, 10);
        let mut buffer = Buffer::empty(baixa);
        let mut cliques = CliquesSecao::default();
        let resto = desenhar_secao(&mut buffer, baixa, &trabalhos, &palette, &mut cliques);
        assert_eq!(resto.height, PASTAS_MINIMAS);
        let minima = Rect::new(0, 0, 28, 8);
        let mut cliques = CliquesSecao::default();
        assert_eq!(
            desenhar_secao(&mut buffer, minima, &trabalhos, &palette, &mut cliques),
            minima
        );
        assert!(cliques.visoes.is_empty());
    }

    #[test]
    fn fila_agrupa_por_situacao_com_tipo_titulo_cliente_e_data() {
        let palette = Palette::pretorian();
        let mut trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, None);
        trabalhos.escolher_visao(4);
        let area = Rect::new(0, 0, 46, 24);
        let mut buffer = Buffer::empty(area);
        let cliques = desenhar_fila(&mut buffer, area, &trabalhos, &palette).unwrap();
        let tela = texto(&buffer);
        for esperado in [
            "ATIVIDADES",
            "● Hub ao vivo",
            "Todas",
            "4 abertos · 2 atrasados",
            "ATRASADA · 2",
            "Contestação",
            "fatal 18/12",
            "Prazo · Maria Souza",
            "Montar pasta de provas",
            "Tarefa ",
            "HOJE · 1",
            "Recurso inominado",
            "NESTA SEMANA · 1",
            "Acompanhamento · José Dias",
        ] {
            assert!(tela.contains(esperado), "{esperado}\n{tela}");
        }
        assert!(!tela.contains("Reunião de alinhamento"));
        let posicao = |grupo: &str| tela.find(grupo).unwrap();
        assert!(posicao("ATRASADA") < posicao("HOJE · 1"));
        assert!(posicao("HOJE · 1") < posicao("NESTA SEMANA"));
        // Duas linhas por trabalho, sem ação enquanto nada está escolhido.
        assert_eq!(cliques.linhas.len(), 8);
        assert!(cliques.conversa.is_none());
        assert_eq!(buffer[(10, 10)].bg, palette.sidebar_bg);
        assert!(!tela.contains('│') && !tela.contains('─'));

        let (id, espaco) = trabalhos.marcar("p1").unwrap();
        assert_eq!((id.as_str(), espaco), ("p1", None));
        let mut buffer = Buffer::empty(area);
        let cliques = desenhar_fila(&mut buffer, area, &trabalhos, &palette).unwrap();
        let tela = texto(&buffer);
        assert!(tela.contains("▌Contestação"), "{tela}");
        assert!(tela.contains(" Abrir conversa "), "{tela}");
        let (botao, id) = cliques.conversa.unwrap();
        assert_eq!(id, "p1");
        assert_eq!(buffer[(botao.x, botao.y)].bg, palette.accent);
        assert_eq!(buffer[(20, botao.y - 2)].bg, palette.active_row_bg);
    }

    #[test]
    fn fila_tem_linha_propria_para_cada_estado_do_hub_e_para_o_erro_da_porta() {
        let palette = Palette::pretorian();
        let area = Rect::new(0, 0, 46, 24);
        let desenhar = |trabalhos: &Trabalhos| {
            let mut buffer = Buffer::empty(area);
            desenhar_fila(&mut buffer, area, trabalhos, &palette).unwrap();
            texto(&buffer)
        };
        let com_estado = |estado: &str| {
            let estado = format!(r#""estado":"{estado}""#);
            let fila = FILA_DE_TESTE.replace(r#""estado":"atual""#, &estado);
            Trabalhos::para_teste(&fila, None)
        };

        // Sem sessão ou com acesso recusado, a lista lida antes não aparece.
        let sem_sessao = com_estado("sem-sessao");
        let tela = desenhar(&sem_sessao);
        assert!(tela.contains("● Entre no Pretorian"), "{tela}");
        assert!(tela.contains("Entre no Pretorian para ver"), "{tela}");
        assert_eq!(sem_sessao.contagens[4], 0);
        assert!(!tela.contains("Contestação"));

        let recusado = com_estado("recusado");
        let tela = desenhar(&recusado);
        assert!(tela.contains("● Sem acesso ao Hub"), "{tela}");
        assert!(tela.contains("Sua conta não tem acesso"), "{tela}");
        assert_eq!(recusado.contagens[4], 0);

        let mut desatualizado = com_estado("desatualizado");
        desatualizado.escolher_visao(4);
        let tela = desenhar(&desatualizado);
        assert!(tela.contains("● Hub sem resposta"), "{tela}");
        assert!(tela.contains("O Hub não respondeu"), "{tela}");
        assert!(tela.contains("Contestação"), "{tela}");

        let sem_leitura = Trabalhos::novo(Some(PathBuf::new()), None);
        assert!(desenhar(&sem_leitura).contains("Lendo o Hub…"));

        let mut trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, None);
        let erro = "O trabalho saiu da última leitura do Hub.";
        let resposta = Resposta {
            conversa: None,
            resultado: interpretar_resposta(&format!(r#"{{"erro": "{erro}"}}"#), false),
        };
        trancar(&trabalhos.respostas).push(resposta);
        assert!(trabalhos.receber_respostas());
        let tela = desenhar(&trabalhos);
        assert!(tela.contains(erro), "{tela}");
        assert!(tela.contains("Nenhuma conversa está"), "{tela}");
    }

    #[test]
    fn resposta_da_porta_vira_texto_de_erro_ou_aviso() {
        assert_eq!(
            interpretar_resposta(r#"{"espaco": "w1", "item": "p1"}"#, true),
            Ok(None)
        );
        // Vale a última linha não vazia da saída.
        let sem_foco = "aviso\n{\"erro\": \"terminal\", \"codigo\": \"sem-foco\"}\n\n";
        assert_eq!(
            interpretar_resposta(sem_foco, false),
            Err("Nenhuma pasta está em foco no terminal.".into())
        );
        assert_eq!(
            interpretar_resposta(r#"{"erro": "terminal", "codigo": "novo"}"#, false),
            Err("O terminal recusou o pedido (novo).".into())
        );
        assert_eq!(
            interpretar_resposta(r#"{"erro": "Informe --item."}"#, false),
            Err("Informe --item.".into())
        );
        assert!(interpretar_resposta("Traceback (most recent call last):", false).is_err());
        assert!(interpretar_resposta("", true).is_err());
        assert_eq!(
            interpretar_resposta(r#"{"espaco": "w1", "pedido": "sem-instrucao"}"#, true),
            Ok(Some(
                "A conversa abriu, mas o pedido inicial não chegou ao agente.".into()
            ))
        );
        assert_eq!(
            interpretar_resposta(r#"{"espaco": "w1", "pedido": "ok"}"#, true),
            Ok(None)
        );
    }

    #[test]
    fn escolha_sem_pasta_anotada_procura_a_pasta_na_estacao_antes_de_gravar() {
        fn resposta(saida: &str, sucesso: bool) -> Result<(String, bool), String> {
            Ok((saida.to_owned(), sucesso))
        }

        // A estação conhece a pasta da atividade: ela anota, foca e nada é gravado.
        let mut pedidos = Vec::new();
        let resultado = selecionar_na_porta("p1", "geral:hoje", |argumentos| {
            pedidos.push(argumentos.to_vec());
            resposta(r#"{"espaco": "w3"}"#, true)
        });
        assert_eq!(resultado, Ok(None));
        assert_eq!(pedidos.len(), 1);
        assert_eq!(pedidos[0], ["abrir", "--item=p1"]);

        // Sem pasta para a atividade, a escolha é gravada para a conversa em foco.
        let mut pedidos = Vec::new();
        let resultado = selecionar_na_porta("p1", "geral:hoje", |argumentos| {
            pedidos.push(argumentos.to_vec());
            let saida = match argumentos[0].as_str() {
                "abrir" => r#"{"espaco": null}"#,
                _ => r#"{"espaco": "w1", "item": "p1"}"#,
            };
            resposta(saida, true)
        });
        assert_eq!(resultado, Ok(None));
        assert_eq!(pedidos.len(), 2);
        assert_eq!(pedidos[0], ["abrir", "--item=p1"]);
        let gravar = ["selecionar", "--item=p1", "--visao=geral:hoje"];
        assert_eq!(pedidos[1], gravar);

        // Erro da porta ao procurar a pasta aparece e nada é gravado.
        let erro = r#"{"erro": "terminal", "codigo": "sem-terminal"}"#;
        let mut pedidos = Vec::new();
        let resultado = selecionar_na_porta("p1", "geral:hoje", |argumentos| {
            pedidos.push(argumentos.to_vec());
            resposta(erro, false)
        });
        assert_eq!(
            resultado,
            Err("O terminal do Pretorian não foi encontrado.".into())
        );
        assert_eq!(pedidos.len(), 1);
        let sem_porta = selecionar_na_porta("p1", "geral:hoje", |_| Err("sem porta".to_owned()));
        assert_eq!(sem_porta, Err("sem porta".into()));

        assert_eq!(pasta_aberta(r#"{"espaco": "w3"}"#, true), Ok(true));
        assert_eq!(pasta_aberta(r#"{"espaco": null}"#, true), Ok(false));
        assert!(pasta_aberta("", true).is_err());
    }

    #[test]
    fn clique_vale_pelo_identificador_quando_a_fila_muda_de_ordem() {
        fn fila(primeiro: &str, segundo: &str) -> String {
            let comum = r#""tipo":"tarefa","grupo":"atividades","situacao":"hoje""#;
            let itens = format!(r#"{{"id":"{primeiro}",{comum}}},{{"id":"{segundo}",{comum}}}"#);
            let lido = r#""lidoEm":"2026-12-19T12:00:00Z""#;
            format!(r#"{{"versao":1,"estado":"atual",{lido},"itens":[{itens}]}}"#)
        }

        let palette = Palette::pretorian();
        let mut trabalhos = Trabalhos::para_teste(&fila("a1", "b1"), None);
        trabalhos.escolher_visao(4);
        let area = Rect::new(0, 0, 46, 24);
        let mut buffer = Buffer::empty(area);
        let cliques = desenhar_fila(&mut buffer, area, &trabalhos, &palette).unwrap();
        let clicado = cliques.linhas[0].1.clone();
        assert_eq!(clicado, "a1");

        // Uma leitura nova troca a ordem entre o desenho e o clique.
        trabalhos.leitura = interpretar(&fila("b1", "a1"));
        trabalhos.recalcular();
        let (id, _) = trabalhos.marcar(&clicado).unwrap();
        assert_eq!(id, "a1");
        assert_eq!(trabalhos.selecionado.as_deref(), Some("a1"));

        // Trabalho que saiu da fila não é escolhido nem tem conversa pedida.
        trabalhos.leitura = interpretar(&fila("b1", "c1"));
        trabalhos.recalcular();
        assert!(trabalhos.marcar(&clicado).is_none());
        trabalhos.abrir_conversa(&clicado);
        assert!(trabalhos.aviso.is_none());
        assert!(trabalhos.abrindo.is_empty());
    }

    #[test]
    fn pasta_anotada_liga_o_trabalho_a_conversa_e_empresta_o_titulo() {
        let palette = Palette::pretorian();
        let aguardando = pasta_da_atividade("p1", AgentStatus::Blocked);
        let mut trabalhos = Trabalhos::para_teste(FILA_DE_TESTE, Some(&aguardando));
        assert_eq!(trabalhos.contagens[0], 1);
        assert_eq!(trabalhos.titulo_do_espaco("ws_1"), Some("Contestação"));
        assert_eq!(trabalhos.titulo_do_espaco("ws_2"), None);
        let (_, espaco) = trabalhos.marcar("p1").unwrap();
        assert_eq!(espaco.as_deref(), Some("ws_1"));
        let area = Rect::new(0, 0, 46, 24);
        let mut buffer = Buffer::empty(area);
        desenhar_fila(&mut buffer, area, &trabalhos, &palette).unwrap();
        let tela = texto(&buffer);
        assert!(tela.contains("VISÃO GERAL"), "{tela}");
        assert!(tela.contains("◆ aguardando você"), "{tela}");
        assert!(tela.contains(" + chat "), "{tela}");

        let trabalhando = pasta_da_atividade("p1", AgentStatus::Working);
        assert!(trabalhos.vincular(Some(&trabalhando)));
        trabalhos.recalcular();
        assert_eq!(trabalhos.contagens[0], 0);
        assert!(!trabalhos.vincular(Some(&trabalhando)));
        // Anotação fora do formato do identificador não liga pasta nenhuma.
        let estranha = pasta_da_atividade("--item", AgentStatus::Blocked);
        assert!(trabalhos.vincular(Some(&estranha)));
        assert!(trabalhos.vinculos.is_empty());
    }

    #[test]
    fn fila_longa_rola_por_linhas_e_por_pagina() {
        let palette = Palette::pretorian();
        let comum = r#""tipo":"tarefa","grupo":"atividades","situacao":"futura""#;
        let itens = (0..40)
            .map(|n| format!(r#"{{"id":"t{n}","titulo":"Tarefa {n}",{comum}}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let lido = r#""lidoEm":"2026-12-19T12:00:00Z","incompleto":true"#;
        let fila = format!(r#"{{"versao":1,"estado":"atual",{lido},"itens":[{itens}]}}"#);
        let mut trabalhos = Trabalhos::para_teste(&fila, None);
        trabalhos.escolher_visao(5);
        let area = Rect::new(0, 0, 46, 24);
        let mut buffer = Buffer::empty(area);
        let cliques = desenhar_fila(&mut buffer, area, &trabalhos, &palette).unwrap();
        let tela = texto(&buffer);
        assert!(tela.contains("O Hub tem mais trabalhos abertos"), "{tela}");
        assert!(tela.contains("FUTURA · 40"), "{tela}");
        assert!(tela.contains("Tarefa 0"), "{tela}");
        assert!(tela.contains("‹ 1/"), "{tela}");
        assert!(cliques.rolagem_maxima > 0 && cliques.anterior.is_empty());
        assert!(!cliques.proxima.is_empty());

        trabalhos.rolar(1_000, cliques.rolagem_maxima);
        assert_eq!(trabalhos.rolagem, cliques.rolagem_maxima);
        let mut buffer = Buffer::empty(area);
        let cliques = desenhar_fila(&mut buffer, area, &trabalhos, &palette).unwrap();
        let tela = texto(&buffer);
        assert!(tela.contains("Tarefa 39"), "{tela}");
        assert!(!tela.contains("Tarefa 0 "), "{tela}");
        assert!(cliques.proxima.is_empty() && !cliques.anterior.is_empty());
        trabalhos.rolar(-1_000, cliques.rolagem_maxima);
        assert_eq!(trabalhos.rolagem, 0);
    }
}

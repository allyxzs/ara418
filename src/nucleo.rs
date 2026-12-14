//! Núcleo do ARA 418 — Sino: auditor de cron/agendamentos locais.
//!
//! Lê o texto de um crontab (formato de usuário: cinco campos + comando,
//! ou apelidos `@daily`, `@weekly`, …), expande as próximas execuções a
//! partir de uma data de referência, detecta colisões no mesmo minuto,
//! horários impossíveis (30 de fevereiro), campos inválidos, tarefas sem
//! comentário/dono, concentração na virada da hora e riscos de fuso/DST.
//!
//! Nada aqui instala, edita ou executa tarefa alguma: é leitura e conta.
//! Os horários são "de parede" (wall clock), sem fuso — exatamente como o
//! cron os interpreta no relógio local da máquina.

use std::collections::{BTreeMap, BTreeSet};

/// Data/hora de parede com precisão de minuto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Momento {
    pub ano: i32,
    pub mes: u32,
    pub dia: u32,
    pub hora: u32,
    pub minuto: u32,
}

pub fn bissexto(ano: i32) -> bool {
    (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0
}

pub fn dias_no_mes(ano: i32, mes: u32) -> u32 {
    match mes {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if bissexto(ano) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Dias desde 1970-01-01 (algoritmo civil de Howard Hinnant).
pub fn dias_desde_epoch(ano: i32, mes: u32, dia: u32) -> i64 {
    let mut y = ano as i64;
    let m = mes as i64;
    let d = dia as i64;
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverso de [`dias_desde_epoch`]: (ano, mês, dia).
pub fn civil_desde_dias(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = if m <= 2 { y + 1 } else { y };
    (ano as i32, m as u32, d as u32)
}

impl Momento {
    pub fn novo(ano: i32, mes: u32, dia: u32, hora: u32, minuto: u32) -> Option<Momento> {
        if !(1..=12).contains(&mes)
            || dia < 1
            || dia > dias_no_mes(ano, mes)
            || hora > 23
            || minuto > 59
        {
            return None;
        }
        Some(Momento {
            ano,
            mes,
            dia,
            hora,
            minuto,
        })
    }

    /// Minutos desde 1970-01-01T00:00 (de parede, sem fuso).
    pub fn minutos_epoch(&self) -> i64 {
        dias_desde_epoch(self.ano, self.mes, self.dia) * 1440
            + self.hora as i64 * 60
            + self.minuto as i64
    }

    pub fn de_minutos_epoch(total: i64) -> Momento {
        let dias = total.div_euclid(1440);
        let resto = total.rem_euclid(1440);
        let (ano, mes, dia) = civil_desde_dias(dias);
        Momento {
            ano,
            mes,
            dia,
            hora: (resto / 60) as u32,
            minuto: (resto % 60) as u32,
        }
    }

    pub fn somar_dias(&self, dias: i64) -> Momento {
        Momento::de_minutos_epoch(self.minutos_epoch() + dias * 1440)
    }

    /// 0 = domingo … 6 = sábado. 1970-01-01 foi uma quinta-feira (4).
    pub fn dia_da_semana(&self) -> u32 {
        (dias_desde_epoch(self.ano, self.mes, self.dia) + 4).rem_euclid(7) as u32
    }

    pub fn nome_dia_semana(&self) -> &'static str {
        [
            "domingo",
            "segunda-feira",
            "terça-feira",
            "quarta-feira",
            "quinta-feira",
            "sexta-feira",
            "sábado",
        ][self.dia_da_semana() as usize]
    }

    /// `2026-01-05 02:00`
    pub fn texto(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            self.ano, self.mes, self.dia, self.hora, self.minuto
        )
    }

    /// `2026-01-05T02:00`
    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            self.ano, self.mes, self.dia, self.hora, self.minuto
        )
    }

    /// Aceita `2026-01-05T02:00` ou `2026-01-05 02:00` (segundos opcionais,
    /// ignorados apenas se forem `:00`).
    pub fn analisar(texto: &str) -> Result<Momento, String> {
        let t = texto.trim().replace(' ', "T");
        let (data, hora) = t
            .split_once('T')
            .ok_or_else(|| format!("referência inválida: '{}' (esperado AAAA-MM-DDTHH:MM)", texto))?;
        let dp: Vec<&str> = data.split('-').collect();
        let hp: Vec<&str> = hora.split(':').collect();
        if dp.len() != 3 || !(2..=3).contains(&hp.len()) {
            return Err(format!(
                "referência inválida: '{}' (esperado AAAA-MM-DDTHH:MM)",
                texto
            ));
        }
        let numero = |s: &str| -> Result<i64, String> {
            s.parse::<i64>()
                .map_err(|_| format!("referência inválida: '{}'", texto))
        };
        if hp.len() == 3 && numero(hp[2])? != 0 {
            return Err("a referência tem precisão de minuto; segundos devem ser :00".to_string());
        }
        Momento::novo(
            numero(dp[0])? as i32,
            numero(dp[1])? as u32,
            numero(dp[2])? as u32,
            numero(hp[0])? as u32,
            numero(hp[1])? as u32,
        )
        .ok_or_else(|| format!("data inexistente na referência: '{}'", texto))
    }
}

/// Expressão cron de cinco campos já expandida em conjuntos.
#[derive(Debug, Clone, PartialEq)]
pub struct Expressao {
    pub minutos: BTreeSet<u32>,
    pub horas: BTreeSet<u32>,
    pub dias_mes: BTreeSet<u32>,
    pub meses: BTreeSet<u32>,
    /// 0 = domingo … 6 = sábado (7 é normalizado para 0).
    pub dias_semana: BTreeSet<u32>,
    pub dia_mes_restrito: bool,
    pub dia_semana_restrito: bool,
}

const MESES: [(&str, u32); 12] = [
    ("JAN", 1),
    ("FEB", 2),
    ("MAR", 3),
    ("APR", 4),
    ("MAY", 5),
    ("JUN", 6),
    ("JUL", 7),
    ("AUG", 8),
    ("SEP", 9),
    ("OCT", 10),
    ("NOV", 11),
    ("DEC", 12),
];
const SEMANA: [(&str, u32); 7] = [
    ("SUN", 0),
    ("MON", 1),
    ("TUE", 2),
    ("WED", 3),
    ("THU", 4),
    ("FRI", 5),
    ("SAT", 6),
];

fn valor_campo(
    token: &str,
    minimo: u32,
    maximo: u32,
    nomes: &[(&str, u32)],
    campo: &str,
) -> Result<u32, String> {
    let maiusculo = token.to_ascii_uppercase();
    for (nome, v) in nomes {
        if maiusculo == *nome {
            return Ok(*v);
        }
    }
    let v: u32 = token
        .parse()
        .map_err(|_| format!("valor inválido '{}' no campo {}", token, campo))?;
    if v < minimo || v > maximo {
        return Err(format!(
            "valor {} fora do intervalo {}–{} no campo {}",
            v, minimo, maximo, campo
        ));
    }
    Ok(v)
}

/// Expande um campo cron: `*`, `*/n`, `a`, `a-b`, `a-b/n`, `a/n` e listas.
pub fn expandir_campo(
    texto: &str,
    minimo: u32,
    maximo: u32,
    nomes: &[(&str, u32)],
    campo: &str,
) -> Result<BTreeSet<u32>, String> {
    let mut conjunto = BTreeSet::new();
    if texto.is_empty() {
        return Err(format!("campo {} vazio", campo));
    }
    for parte in texto.split(',') {
        if parte.is_empty() {
            return Err(format!("item vazio na lista do campo {}", campo));
        }
        let (base, passo) = match parte.split_once('/') {
            Some((b, p)) => {
                let passo: u32 = p
                    .parse()
                    .map_err(|_| format!("passo inválido '{}' no campo {}", p, campo))?;
                if passo == 0 {
                    return Err(format!("passo zero no campo {}", campo));
                }
                (b, passo)
            }
            None => (parte, 1),
        };
        let (inicio, fim) = if base == "*" {
            (minimo, maximo)
        } else if let Some((a, b)) = base.split_once('-') {
            (
                valor_campo(a, minimo, maximo, nomes, campo)?,
                valor_campo(b, minimo, maximo, nomes, campo)?,
            )
        } else {
            let v = valor_campo(base, minimo, maximo, nomes, campo)?;
            // `a/n` significa `a-max/n` no cron clássico.
            if parte.contains('/') {
                (v, maximo)
            } else {
                (v, v)
            }
        };
        if inicio > fim {
            return Err(format!(
                "intervalo invertido '{}' no campo {}",
                parte, campo
            ));
        }
        let mut v = inicio;
        while v <= fim {
            conjunto.insert(v);
            v += passo;
        }
    }
    if conjunto.is_empty() {
        return Err(format!("campo {} sem valores", campo));
    }
    Ok(conjunto)
}

/// Analisa os cinco campos de uma expressão cron.
pub fn analisar_expressao(campos: &[&str]) -> Result<Expressao, String> {
    if campos.len() != 5 {
        return Err(format!(
            "esperados 5 campos cron, encontrados {}",
            campos.len()
        ));
    }
    let minutos = expandir_campo(campos[0], 0, 59, &[], "minuto")?;
    let horas = expandir_campo(campos[1], 0, 23, &[], "hora")?;
    let dias_mes = expandir_campo(campos[2], 1, 31, &[], "dia do mês")?;
    let meses = expandir_campo(campos[3], 1, 12, &MESES, "mês")?;
    let mut dias_semana = expandir_campo(campos[4], 0, 7, &SEMANA, "dia da semana")?;
    if dias_semana.remove(&7) {
        dias_semana.insert(0);
    }
    Ok(Expressao {
        minutos,
        horas,
        dias_mes,
        meses,
        dias_semana,
        dia_mes_restrito: campos[2] != "*",
        dia_semana_restrito: campos[4] != "*",
    })
}

/// Apelidos `@daily` etc. → cinco campos. `@reboot` devolve `None` interno
/// sinalizado pelo chamador.
pub fn apelido(nome: &str) -> Option<Option<&'static str>> {
    match nome {
        "@yearly" | "@annually" => Some(Some("0 0 1 1 *")),
        "@monthly" => Some(Some("0 0 1 * *")),
        "@weekly" => Some(Some("0 0 * * 0")),
        "@daily" | "@midnight" => Some(Some("0 0 * * *")),
        "@hourly" => Some(Some("0 * * * *")),
        "@reboot" => Some(None),
        _ => None,
    }
}

impl Expressao {
    /// O dia casa? Regra clássica: se dia-do-mês e dia-da-semana estão
    /// ambos restritos, basta um dos dois casar (OU, não E).
    pub fn dia_casa(&self, momento: &Momento) -> bool {
        if !self.meses.contains(&momento.mes) {
            return false;
        }
        let mes_casa = self.dias_mes.contains(&momento.dia);
        let semana_casa = self.dias_semana.contains(&momento.dia_da_semana());
        match (self.dia_mes_restrito, self.dia_semana_restrito) {
            (true, true) => mes_casa || semana_casa,
            (true, false) => mes_casa,
            (false, true) => semana_casa,
            (false, false) => true,
        }
    }

    pub fn casa(&self, momento: &Momento) -> bool {
        self.minutos.contains(&momento.minuto)
            && self.horas.contains(&momento.hora)
            && self.dia_casa(momento)
    }

    /// Horário que nunca ocorre: só é impossível quando o dia da semana
    /// não pode "salvar" a data pela regra do OU — ou seja, dia da semana
    /// livre e nenhum par (mês, dia do mês) existe em ano algum
    /// (fevereiro conta com 29, por causa dos bissextos).
    pub fn impossivel(&self) -> bool {
        if self.dia_semana_restrito || !self.dia_mes_restrito {
            return false;
        }
        !self.meses.iter().any(|&mes| {
            let teto = if mes == 2 { 29 } else { dias_no_mes(2026, mes) };
            self.dias_mes.iter().any(|&d| d <= teto)
        })
    }

    pub fn so_bissexto(&self) -> bool {
        !self.dia_semana_restrito
            && self.dia_mes_restrito
            && self.meses.len() == 1
            && self.meses.contains(&2)
            && self.dias_mes.len() == 1
            && self.dias_mes.contains(&29)
    }

    /// Próximas `n` execuções a partir da referência (inclusive),
    /// procurando até 8 anos à frente — cobre 29 de fevereiro com folga.
    pub fn proximas(&self, referencia: &Momento, n: usize) -> Vec<Momento> {
        let mut saida = Vec::new();
        if n == 0 || self.impossivel() {
            return saida;
        }
        let inicio = referencia.minutos_epoch();
        for desloc in 0..=(366 * 8) {
            let dia = referencia.somar_dias(desloc);
            let base = Momento {
                hora: 0,
                minuto: 0,
                ..dia
            };
            if !self.dia_casa(&base) {
                continue;
            }
            for &hora in &self.horas {
                for &minuto in &self.minutos {
                    let candidato = Momento {
                        hora,
                        minuto,
                        ..base
                    };
                    if candidato.minutos_epoch() >= inicio {
                        saida.push(candidato);
                        if saida.len() >= n {
                            return saida;
                        }
                    }
                }
            }
        }
        saida
    }

    /// Execuções no intervalo [início, início + dias).
    pub fn execucoes_na_janela(&self, inicio: &Momento, dias: i64) -> Vec<Momento> {
        let mut saida = Vec::new();
        if self.impossivel() {
            return saida;
        }
        let de = inicio.minutos_epoch();
        let ate = de + dias * 1440;
        for desloc in 0..dias {
            let dia = inicio.somar_dias(desloc);
            let base = Momento {
                hora: 0,
                minuto: 0,
                ..dia
            };
            if !self.dia_casa(&base) {
                continue;
            }
            for &hora in &self.horas {
                for &minuto in &self.minutos {
                    let candidato = Momento {
                        hora,
                        minuto,
                        ..base
                    };
                    let t = candidato.minutos_epoch();
                    if t >= de && t < ate {
                        saida.push(candidato);
                    }
                }
            }
        }
        saida
    }
}

/// Uma linha de tarefa do crontab.
#[derive(Debug, Clone, PartialEq)]
pub struct Tarefa {
    pub linha: usize,
    pub expressao_texto: String,
    pub comando: String,
    /// Comentário imediatamente acima da tarefa (dono/descrição), se houver.
    pub comentario: Option<String>,
    pub expressao: Option<Expressao>,
    pub erro: Option<String>,
    pub reboot: bool,
    pub proximas: Vec<Momento>,
    pub execucoes_7d: usize,
}

/// Achado da auditoria.
#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    /// `erro`, `aviso` ou `info`.
    pub severidade: &'static str,
    pub tipo: &'static str,
    pub linha: Option<usize>,
    pub mensagem: String,
}

/// Minuto em que duas ou mais tarefas disparam juntas.
#[derive(Debug, Clone, PartialEq)]
pub struct Colisao {
    pub quando: Momento,
    /// Números de linha das tarefas envolvidas.
    pub linhas: Vec<usize>,
}

/// Resultado completo da auditoria.
#[derive(Debug, Clone, PartialEq)]
pub struct Auditoria {
    pub referencia: Momento,
    pub tarefas: Vec<Tarefa>,
    pub achados: Vec<Achado>,
    pub colisoes: Vec<Colisao>,
    pub total_eventos_7d: usize,
    pub fuso_declarado: Option<String>,
}

impl Auditoria {
    pub fn validas(&self) -> usize {
        self.tarefas
            .iter()
            .filter(|t| t.expressao.is_some() && !t.expressao.as_ref().unwrap().impossivel())
            .count()
    }
    pub fn invalidas(&self) -> usize {
        self.tarefas.iter().filter(|t| t.erro.is_some()).count()
    }
    pub fn impossiveis(&self) -> usize {
        self.tarefas
            .iter()
            .filter(|t| {
                t.expressao
                    .as_ref()
                    .map(|e| e.impossivel())
                    .unwrap_or(false)
            })
            .count()
    }
    pub fn sem_comentario(&self) -> usize {
        self.tarefas
            .iter()
            .filter(|t| t.comentario.is_none())
            .count()
    }
    /// Tarefas agendadas que disparam no minuto 0 (virada da hora).
    pub fn no_minuto_zero(&self) -> usize {
        self.tarefas
            .iter()
            .filter(|t| {
                t.expressao
                    .as_ref()
                    .map(|e| !e.impossivel() && e.minutos.contains(&0))
                    .unwrap_or(false)
            })
            .count()
    }
    pub fn contar(&self, severidade: &str) -> usize {
        self.achados
            .iter()
            .filter(|a| a.severidade == severidade)
            .count()
    }
    /// Tarefas distintas que tocam cada hora do dia (0–23).
    pub fn tarefas_por_hora(&self) -> [usize; 24] {
        let mut por_hora = [0usize; 24];
        for tarefa in &self.tarefas {
            if let Some(expr) = &tarefa.expressao {
                if expr.impossivel() {
                    continue;
                }
                for &hora in &expr.horas {
                    por_hora[hora as usize] += 1;
                }
            }
        }
        por_hora
    }
}

fn eh_atribuicao_env(linha: &str) -> Option<(String, String)> {
    let (nome, valor) = linha.split_once('=')?;
    let nome = nome.trim();
    if nome.is_empty()
        || !nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        || nome.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true)
    {
        return None;
    }
    // Uma tarefa cron começa com dígito, `*` ou `@`; `NOME=valor` é ambiente.
    Some((nome.to_string(), valor.trim().trim_matches('"').to_string()))
}

const TETO_EVENTOS: usize = 250_000;

/// Audita o texto de um crontab a partir da referência (inclusive).
/// Janela de colisões: os 7 dias seguintes à referência.
pub fn auditar(texto: &str, referencia: &Momento) -> Auditoria {
    let mut tarefas: Vec<Tarefa> = Vec::new();
    let mut achados: Vec<Achado> = Vec::new();
    let mut comentario_pendente: Option<String> = None;
    let mut fuso_declarado: Option<String> = None;

    for (indice, bruta) in texto.lines().enumerate() {
        let numero = indice + 1;
        let linha = bruta.trim();
        if linha.is_empty() {
            comentario_pendente = None;
            continue;
        }
        if let Some(comentario) = linha.strip_prefix('#') {
            let texto_comentario = comentario.trim().to_string();
            comentario_pendente = Some(match comentario_pendente {
                Some(anterior) => format!("{} {}", anterior, texto_comentario),
                None => texto_comentario,
            });
            continue;
        }
        if let Some((nome, valor)) = eh_atribuicao_env(linha) {
            if nome == "TZ" || nome == "CRON_TZ" {
                fuso_declarado = Some(valor);
            }
            comentario_pendente = None;
            continue;
        }

        let comentario = comentario_pendente.take();
        let mut tarefa = Tarefa {
            linha: numero,
            expressao_texto: String::new(),
            comando: String::new(),
            comentario,
            expressao: None,
            erro: None,
            reboot: false,
            proximas: Vec::new(),
            execucoes_7d: 0,
        };

        if linha.starts_with('@') {
            let mut partes = linha.splitn(2, char::is_whitespace);
            let nome_apelido = partes.next().unwrap_or("");
            let comando = partes.next().unwrap_or("").trim().to_string();
            tarefa.expressao_texto = nome_apelido.to_string();
            tarefa.comando = comando;
            match apelido(nome_apelido) {
                Some(Some(cinco)) => {
                    let campos: Vec<&str> = cinco.split_whitespace().collect();
                    tarefa.expressao = analisar_expressao(&campos).ok();
                    if tarefa.comando.is_empty() {
                        tarefa.erro = Some("apelido sem comando".to_string());
                    }
                }
                Some(None) => {
                    tarefa.reboot = true;
                    if tarefa.comando.is_empty() {
                        tarefa.erro = Some("@reboot sem comando".to_string());
                    }
                }
                None => {
                    tarefa.erro = Some(format!("apelido desconhecido: {}", nome_apelido));
                }
            }
        } else {
            // Cinco campos + comando (o comando pode ter espaços).
            let mut campos: Vec<&str> = Vec::new();
            let mut resto = linha;
            for _ in 0..5 {
                let cortado = resto.trim_start();
                match cortado.find(char::is_whitespace) {
                    Some(pos) => {
                        campos.push(&cortado[..pos]);
                        resto = &cortado[pos..];
                    }
                    None => {
                        campos.push(cortado);
                        resto = "";
                        break;
                    }
                }
            }
            tarefa.expressao_texto = campos.join(" ");
            tarefa.comando = resto.trim().to_string();
            if campos.len() < 5 {
                tarefa.erro = Some(format!(
                    "linha incompleta: {} campo(s), esperados 5 + comando",
                    campos.len()
                ));
            } else if tarefa.comando.is_empty() {
                tarefa.erro = Some("expressão sem comando".to_string());
            } else {
                match analisar_expressao(&campos) {
                    Ok(expr) => tarefa.expressao = Some(expr),
                    Err(e) => tarefa.erro = Some(e),
                }
            }
        }
        tarefas.push(tarefa);
    }

    // Próximas execuções e janela de 7 dias.
    let mut por_minuto: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    let mut total_eventos = 0usize;
    let mut truncado = false;
    for tarefa in tarefas.iter_mut() {
        if let Some(expr) = &tarefa.expressao {
            tarefa.proximas = expr.proximas(referencia, 3);
            let eventos = expr.execucoes_na_janela(referencia, 7);
            tarefa.execucoes_7d = eventos.len();
            for evento in eventos {
                if total_eventos >= TETO_EVENTOS {
                    truncado = true;
                    break;
                }
                total_eventos += 1;
                por_minuto
                    .entry(evento.minutos_epoch())
                    .or_default()
                    .push(tarefa.linha);
            }
        }
    }
    let colisoes: Vec<Colisao> = por_minuto
        .into_iter()
        .filter(|(_, linhas)| linhas.len() >= 2)
        .map(|(t, linhas)| Colisao {
            quando: Momento::de_minutos_epoch(t),
            linhas,
        })
        .collect();

    // Achados por tarefa.
    for tarefa in &tarefas {
        if let Some(erro) = &tarefa.erro {
            achados.push(Achado {
                severidade: "erro",
                tipo: "campo-invalido",
                linha: Some(tarefa.linha),
                mensagem: format!("linha {}: {}", tarefa.linha, erro),
            });
        }
        if let Some(expr) = &tarefa.expressao {
            if expr.impossivel() {
                achados.push(Achado {
                    severidade: "erro",
                    tipo: "horario-impossivel",
                    linha: Some(tarefa.linha),
                    mensagem: format!(
                        "linha {}: '{}' nunca ocorre (dia do mês inexistente nos meses escolhidos)",
                        tarefa.linha, tarefa.expressao_texto
                    ),
                });
            } else if expr.so_bissexto() {
                achados.push(Achado {
                    severidade: "info",
                    tipo: "bissexto",
                    linha: Some(tarefa.linha),
                    mensagem: format!(
                        "linha {}: só dispara em 29 de fevereiro, em anos bissextos",
                        tarefa.linha
                    ),
                });
            }
            if expr.dia_mes_restrito && expr.dia_semana_restrito {
                achados.push(Achado {
                    severidade: "aviso",
                    tipo: "dia-mes-ou-semana",
                    linha: Some(tarefa.linha),
                    mensagem: format!(
                        "linha {}: dia do mês e dia da semana restritos — o cron dispara quando UM dos dois casa (OU), não os dois",
                        tarefa.linha
                    ),
                });
            }
            if tarefa.execucoes_7d >= 7 * 24 * 12 {
                achados.push(Achado {
                    severidade: "aviso",
                    tipo: "frequencia-alta",
                    linha: Some(tarefa.linha),
                    mensagem: format!(
                        "linha {}: {} execuções em 7 dias (a cada 5 minutos ou menos)",
                        tarefa.linha, tarefa.execucoes_7d
                    ),
                });
            }
        }
        if tarefa.reboot {
            achados.push(Achado {
                severidade: "info",
                tipo: "reboot",
                linha: Some(tarefa.linha),
                mensagem: format!(
                    "linha {}: @reboot não tem horário — roda na subida do serviço cron",
                    tarefa.linha
                ),
            });
        }
        if tarefa.comentario.is_none() {
            achados.push(Achado {
                severidade: "aviso",
                tipo: "sem-comentario",
                linha: Some(tarefa.linha),
                mensagem: format!(
                    "linha {}: tarefa sem comentário acima — ninguém sabe o dono nem o porquê",
                    tarefa.linha
                ),
            });
        }
        // `%` sem escape vira quebra de linha + stdin no cron.
        let bytes = tarefa.comando.as_bytes();
        let mut pct_sem_escape = false;
        for i in 0..bytes.len() {
            if bytes[i] == b'%' && (i == 0 || bytes[i - 1] != b'\\') {
                pct_sem_escape = true;
            }
        }
        if pct_sem_escape {
            achados.push(Achado {
                severidade: "aviso",
                tipo: "percentual",
                linha: Some(tarefa.linha),
                mensagem: format!(
                    "linha {}: '%' sem escape no comando — o cron o transforma em quebra de linha e manda o resto como entrada (use \\%)",
                    tarefa.linha
                ),
            });
        }
        let primeiro = tarefa.comando.split_whitespace().next().unwrap_or("");
        if !primeiro.is_empty()
            && !primeiro.starts_with('/')
            && !primeiro.contains('=')
            && !matches!(primeiro, "cd" | "echo" | "test" | "[" | "export" | "source" | ".")
        {
            achados.push(Achado {
                severidade: "aviso",
                tipo: "caminho-relativo",
                linha: Some(tarefa.linha),
                mensagem: format!(
                    "linha {}: comando '{}' sem caminho absoluto — depende do PATH enxuto do cron",
                    tarefa.linha, primeiro
                ),
            });
        }
    }

    // Duplicatas exatas (mesma expressão e mesmo comando).
    let mut vistas: BTreeMap<(String, String), usize> = BTreeMap::new();
    for tarefa in &tarefas {
        let chave = (
            tarefa.expressao_texto.clone(),
            tarefa.comando.clone(),
        );
        if let Some(&primeira) = vistas.get(&chave) {
            achados.push(Achado {
                severidade: "aviso",
                tipo: "duplicada",
                linha: Some(tarefa.linha),
                mensagem: format!(
                    "linha {}: duplicata exata da linha {} (mesma expressão e comando)",
                    tarefa.linha, primeira
                ),
            });
        } else {
            vistas.insert(chave, tarefa.linha);
        }
    }

    // Concentração na virada da hora.
    let validas = tarefas
        .iter()
        .filter(|t| {
            t.expressao
                .as_ref()
                .map(|e| !e.impossivel())
                .unwrap_or(false)
        })
        .count();
    let minuto_zero = tarefas
        .iter()
        .filter(|t| {
            t.expressao
                .as_ref()
                .map(|e| !e.impossivel() && e.minutos.contains(&0))
                .unwrap_or(false)
        })
        .count();
    if minuto_zero >= 3 && validas > 0 && minuto_zero * 5 >= validas * 2 {
        achados.push(Achado {
            severidade: "aviso",
            tipo: "virada-da-hora",
            linha: None,
            mensagem: format!(
                "{} de {} tarefas agendadas disparam no minuto 0 — concentração na virada da hora; espalhe os minutos (ex.: 7, 22, 37, 52)",
                minuto_zero, validas
            ),
        });
    }

    // Colisões.
    if !colisoes.is_empty() {
        let maior = colisoes.iter().map(|c| c.linhas.len()).max().unwrap_or(0);
        let primeira = &colisoes[0];
        achados.push(Achado {
            severidade: "aviso",
            tipo: "colisao",
            linha: None,
            mensagem: format!(
                "{} minuto(s) com colisão nos próximos 7 dias (até {} tarefas juntas); primeira: {} — linhas {}",
                colisoes.len(),
                maior,
                primeira.quando.texto(),
                primeira
                    .linhas
                    .iter()
                    .map(|l| l.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    if truncado {
        achados.push(Achado {
            severidade: "aviso",
            tipo: "janela-truncada",
            linha: None,
            mensagem: format!(
                "janela de colisões truncada em {} eventos — tarefas frequentes demais para enumerar tudo",
                TETO_EVENTOS
            ),
        });
    }

    // Fuso/DST documentados.
    let madrugada: Vec<usize> = tarefas
        .iter()
        .filter(|t| {
            t.expressao
                .as_ref()
                .map(|e| e.horas.len() < 24 && e.horas.iter().any(|h| *h <= 3))
                .unwrap_or(false)
        })
        .map(|t| t.linha)
        .collect();
    if !madrugada.is_empty() {
        achados.push(Achado {
            severidade: "info",
            tipo: "dst",
            linha: None,
            mensagem: format!(
                "linhas {} disparam entre 00:00 e 03:59 — na virada do horário de verão (onde ele existe) esse horário pode não existir ou se repetir, e o cron pode pular ou duplicar a tarefa",
                madrugada
                    .iter()
                    .map(|l| l.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    if !tarefas.is_empty() {
        achados.push(Achado {
            severidade: "info",
            tipo: "fuso",
            linha: None,
            mensagem: match &fuso_declarado {
                Some(fuso) => format!(
                    "fuso declarado no arquivo (TZ={}); os horários abaixo são de parede nesse fuso",
                    fuso
                ),
                None => "o arquivo não declara fuso (sem TZ=): o cron usa o relógio local da máquina, e os horários abaixo são de parede, sem conversão".to_string(),
            },
        });
    }
    if tarefas.is_empty() {
        achados.push(Achado {
            severidade: "aviso",
            tipo: "vazio",
            linha: None,
            mensagem: "nenhuma tarefa encontrada no texto".to_string(),
        });
    }

    Auditoria {
        referencia: *referencia,
        tarefas,
        achados,
        colisoes,
        total_eventos_7d: total_eventos,
        fuso_declarado,
    }
}

/// Inteiro com separador de milhar pt-BR (ponto).
pub fn inteiro_pt(valor: u64) -> String {
    let digitos = valor.to_string();
    let mut saida = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i) % 3 == 0 {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

/// Relatório em texto puro da auditoria (CLI `demo`/`scan`).
pub fn relatorio(auditoria: &Auditoria, titulo: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("ARA 418 — Sino · {}\n", crate::SLOGAN));
    s.push_str(&format!("{}\n", titulo));
    s.push_str(&format!(
        "Referência: {} ({}) — próximas execuções a partir daí, inclusive.\n",
        auditoria.referencia.texto(),
        auditoria.referencia.nome_dia_semana()
    ));
    s.push_str(
        "Leitura apenas: nada é instalado nem executado. Horários de parede, sem fuso.\n\n",
    );
    s.push_str(&format!(
        "Tarefas: {} no total · {} agendadas · {} inválida(s) · {} impossível(is) · {} sem comentário\n",
        auditoria.tarefas.len(),
        auditoria.validas(),
        auditoria.invalidas(),
        auditoria.impossiveis(),
        auditoria.sem_comentario()
    ));
    s.push_str(&format!(
        "Próximos 7 dias: {} eventos · {} minuto(s) com colisão · {} tarefa(s) no minuto 0\n\n",
        inteiro_pt(auditoria.total_eventos_7d as u64),
        auditoria.colisoes.len(),
        auditoria.no_minuto_zero()
    ));

    s.push_str("Tarefas e próximas execuções:\n");
    for tarefa in &auditoria.tarefas {
        let dono = tarefa
            .comentario
            .as_deref()
            .unwrap_or("(sem comentário/dono)");
        s.push_str(&format!(
            "  linha {:>2}  {:<16} {}  [{}]\n",
            tarefa.linha, tarefa.expressao_texto, tarefa.comando, dono
        ));
        if let Some(erro) = &tarefa.erro {
            s.push_str(&format!("           erro: {}\n", erro));
        } else if tarefa.reboot {
            s.push_str("           @reboot: sem horário, roda na subida do cron\n");
        } else if tarefa.proximas.is_empty() {
            s.push_str("           nunca dispara (horário impossível)\n");
        } else {
            let lista: Vec<String> = tarefa
                .proximas
                .iter()
                .map(|m| format!("{} ({})", m.texto(), &m.nome_dia_semana()[..3]))
                .collect();
            s.push_str(&format!(
                "           próximas: {} · {}× em 7 dias\n",
                lista.join(" · "),
                inteiro_pt(tarefa.execucoes_7d as u64)
            ));
        }
    }

    if !auditoria.colisoes.is_empty() {
        s.push_str("\nColisões (mesmo minuto, próximos 7 dias):\n");
        for colisao in auditoria.colisoes.iter().take(10) {
            s.push_str(&format!(
                "  {} ({}) — linhas {}\n",
                colisao.quando.texto(),
                colisao.quando.nome_dia_semana(),
                colisao
                    .linhas
                    .iter()
                    .map(|l| l.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if auditoria.colisoes.len() > 10 {
            s.push_str(&format!(
                "  … e mais {} minuto(s) com colisão\n",
                auditoria.colisoes.len() - 10
            ));
        }
    }

    s.push_str(&format!(
        "\nAchados: {} erro(s) · {} aviso(s) · {} info\n",
        auditoria.contar("erro"),
        auditoria.contar("aviso"),
        auditoria.contar("info")
    ));
    for achado in &auditoria.achados {
        s.push_str(&format!("  [{:<5}] {}\n", achado.severidade, achado.mensagem));
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    fn referencia() -> Momento {
        Momento::novo(2026, 1, 5, 0, 0).unwrap()
    }

    #[test]
    fn calendario_civil() {
        assert_eq!(dias_desde_epoch(1970, 1, 1), 0);
        assert_eq!(civil_desde_dias(0), (1970, 1, 1));
        assert_eq!(referencia().dia_da_semana(), 1); // segunda-feira
        assert_eq!(Momento::novo(2026, 2, 30, 0, 0), None);
        assert!(Momento::novo(2028, 2, 29, 0, 0).is_some());
        assert_eq!(
            Momento::analisar("2026-01-05T02:00").unwrap().texto(),
            "2026-01-05 02:00"
        );
        assert!(Momento::analisar("2026-02-30T02:00").is_err());
    }

    #[test]
    fn campos_e_nomes() {
        let expr = analisar_expressao(&["*/15", "9-17/2", "*", "JAN,MAR", "MON-FRI"]).unwrap();
        assert_eq!(expr.minutos.iter().copied().collect::<Vec<_>>(), vec![0, 15, 30, 45]);
        assert_eq!(expr.horas.iter().copied().collect::<Vec<_>>(), vec![9, 11, 13, 15, 17]);
        assert_eq!(expr.meses.iter().copied().collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(expr.dias_semana.iter().copied().collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
        let domingo = analisar_expressao(&["0", "0", "*", "*", "7"]).unwrap();
        assert!(domingo.dias_semana.contains(&0));
    }

    #[test]
    fn campos_invalidos() {
        assert!(analisar_expressao(&["99", "0", "*", "*", "*"]).is_err());
        assert!(analisar_expressao(&["0", "25", "*", "*", "*"]).is_err());
        assert!(analisar_expressao(&["*/0", "*", "*", "*", "*"]).is_err());
        assert!(analisar_expressao(&["0", "0", "*", "FOO", "*"]).is_err());
        assert!(analisar_expressao(&["0", "0", "10-5", "*", "*"]).is_err());
    }

    #[test]
    fn impossivel_e_bissexto() {
        let fev30 = analisar_expressao(&["30", "3", "30", "2", "*"]).unwrap();
        assert!(fev30.impossivel());
        assert!(fev30.proximas(&referencia(), 3).is_empty());
        let fev29 = analisar_expressao(&["0", "0", "29", "2", "*"]).unwrap();
        assert!(!fev29.impossivel() && fev29.so_bissexto());
        assert_eq!(fev29.proximas(&referencia(), 1)[0].texto(), "2028-02-29 00:00");
        // Com dia da semana restrito, a regra do OU salva a data.
        let salvo = analisar_expressao(&["30", "3", "30", "2", "1"]).unwrap();
        assert!(!salvo.impossivel());
        assert_eq!(salvo.proximas(&referencia(), 1)[0].texto(), "2026-02-02 03:30");
    }

    #[test]
    fn proximas_e_colisoes() {
        let texto = "# dono: a\n0 2 * * * /usr/bin/a\n0 2 * * * /usr/bin/b\n";
        let auditoria = auditar(texto, &referencia());
        assert_eq!(auditoria.tarefas.len(), 2);
        assert_eq!(auditoria.tarefas[0].proximas[0].texto(), "2026-01-05 02:00");
        assert_eq!(auditoria.colisoes.len(), 7);
        assert_eq!(auditoria.colisoes[0].linhas, vec![2, 3]);
        assert_eq!(auditoria.sem_comentario(), 1);
    }
}

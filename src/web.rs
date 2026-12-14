//! Interface web local e API JSON, servidor HTTP mínimo em `std::net`.
//!
//! Escuta somente em `127.0.0.1:4180`. A decisão de rotas fica em
//! [`tratar`], função pura (método, caminho, corpo) → resposta, testável
//! sem abrir socket.
//!
//! Rotas:
//! - `GET /` — a torre do sino com mostrador de 24 horas;
//! - `GET /api/saude` — `{"ok":true,...}`;
//! - `GET /api/exemplo` — auditoria do crontab fictício embutido;
//! - `POST /api/auditar` — corpo `{"texto":"<crontab>","referencia":"AAAA-MM-DDTHH:MM"?}`.
//!
//! Status: 200 sucesso, 400 entrada inválida, 404 rota desconhecida,
//! 405 método não permitido na rota. A API nunca lê arquivos do disco nem
//! executa comandos: recebe texto e devolve a auditoria.

use crate::exemplo::{exemplo, referencia_exemplo, CRONTAB_EXEMPLO};
use crate::json::{analisar, Valor};
use crate::nucleo::{auditar, Auditoria, Momento};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

#[derive(Debug, Clone, PartialEq)]
pub struct Resposta {
    pub status: u16,
    pub tipo: &'static str,
    pub corpo: String,
}

fn json_resposta(status: u16, valor: Valor) -> Resposta {
    Resposta {
        status,
        tipo: "application/json; charset=utf-8",
        corpo: valor.para_texto(),
    }
}

fn erro(status: u16, mensagem: &str) -> Resposta {
    json_resposta(
        status,
        Valor::objeto(vec![
            ("ok", Valor::Bool(false)),
            ("erro", Valor::texto(mensagem)),
        ]),
    )
}

/// Auditoria → JSON da API.
pub fn auditoria_para_json(auditoria: &Auditoria) -> Valor {
    let tarefas: Vec<Valor> = auditoria
        .tarefas
        .iter()
        .map(|t| {
            Valor::objeto(vec![
                ("linha", Valor::inteiro(t.linha as i64)),
                ("expressao", Valor::texto(&t.expressao_texto)),
                ("comando", Valor::texto(&t.comando)),
                (
                    "comentario",
                    match &t.comentario {
                        Some(c) => Valor::texto(c),
                        None => Valor::Nulo,
                    },
                ),
                (
                    "erro",
                    match &t.erro {
                        Some(e) => Valor::texto(e),
                        None => Valor::Nulo,
                    },
                ),
                ("reboot", Valor::Bool(t.reboot)),
                (
                    "impossivel",
                    Valor::Bool(
                        t.expressao
                            .as_ref()
                            .map(|e| e.impossivel())
                            .unwrap_or(false),
                    ),
                ),
                (
                    "proximas",
                    Valor::Lista(
                        t.proximas.iter().map(|m| Valor::texto(m.iso())).collect(),
                    ),
                ),
                ("execucoes_7d", Valor::inteiro(t.execucoes_7d as i64)),
                (
                    "horas",
                    Valor::Lista(match &t.expressao {
                        Some(e) => e
                            .horas
                            .iter()
                            .map(|h| Valor::inteiro(*h as i64))
                            .collect(),
                        None => Vec::new(),
                    }),
                ),
                (
                    "minutos",
                    Valor::Lista(match &t.expressao {
                        Some(e) => e
                            .minutos
                            .iter()
                            .map(|m| Valor::inteiro(*m as i64))
                            .collect(),
                        None => Vec::new(),
                    }),
                ),
            ])
        })
        .collect();
    let achados: Vec<Valor> = auditoria
        .achados
        .iter()
        .map(|a| {
            Valor::objeto(vec![
                ("severidade", Valor::texto(a.severidade)),
                ("tipo", Valor::texto(a.tipo)),
                (
                    "linha",
                    match a.linha {
                        Some(l) => Valor::inteiro(l as i64),
                        None => Valor::Nulo,
                    },
                ),
                ("mensagem", Valor::texto(&a.mensagem)),
            ])
        })
        .collect();
    let colisoes: Vec<Valor> = auditoria
        .colisoes
        .iter()
        .map(|c| {
            Valor::objeto(vec![
                ("quando", Valor::texto(c.quando.iso())),
                (
                    "linhas",
                    Valor::Lista(
                        c.linhas
                            .iter()
                            .map(|l| Valor::inteiro(*l as i64))
                            .collect(),
                    ),
                ),
            ])
        })
        .collect();
    Valor::objeto(vec![
        ("ok", Valor::Bool(true)),
        ("nome", Valor::texto(crate::NOME)),
        ("slogan", Valor::texto(crate::SLOGAN)),
        ("referencia", Valor::texto(auditoria.referencia.iso())),
        (
            "resumo",
            Valor::objeto(vec![
                ("tarefas", Valor::inteiro(auditoria.tarefas.len() as i64)),
                ("agendadas", Valor::inteiro(auditoria.validas() as i64)),
                ("invalidas", Valor::inteiro(auditoria.invalidas() as i64)),
                (
                    "impossiveis",
                    Valor::inteiro(auditoria.impossiveis() as i64),
                ),
                (
                    "sem_comentario",
                    Valor::inteiro(auditoria.sem_comentario() as i64),
                ),
                (
                    "no_minuto_zero",
                    Valor::inteiro(auditoria.no_minuto_zero() as i64),
                ),
                (
                    "eventos_7d",
                    Valor::inteiro(auditoria.total_eventos_7d as i64),
                ),
                (
                    "minutos_com_colisao",
                    Valor::inteiro(auditoria.colisoes.len() as i64),
                ),
                ("erros", Valor::inteiro(auditoria.contar("erro") as i64)),
                ("avisos", Valor::inteiro(auditoria.contar("aviso") as i64)),
                ("infos", Valor::inteiro(auditoria.contar("info") as i64)),
            ]),
        ),
        ("tarefas", Valor::Lista(tarefas)),
        ("colisoes", Valor::Lista(colisoes)),
        ("achados", Valor::Lista(achados)),
    ])
}

/// Decisão de rotas, pura e testável.
pub fn tratar(metodo: &str, caminho: &str, corpo: &str) -> Resposta {
    let rota = caminho.split('?').next().unwrap_or(caminho);
    match (metodo, rota) {
        ("GET", "/") => Resposta {
            status: 200,
            tipo: "text/html; charset=utf-8",
            corpo: pagina(),
        },
        ("GET", "/api/saude") => json_resposta(
            200,
            Valor::objeto(vec![
                ("ok", Valor::Bool(true)),
                ("nome", Valor::texto(crate::NOME)),
                ("slogan", Valor::texto(crate::SLOGAN)),
                ("porta", Valor::inteiro(crate::PORTA as i64)),
                ("endereco", Valor::texto(crate::ENDERECO)),
            ]),
        ),
        ("GET", "/api/exemplo") => json_resposta(200, auditoria_para_json(&exemplo())),
        ("POST", "/api/auditar") => {
            let documento = match analisar(corpo) {
                Ok(v) => v,
                Err(e) => return erro(400, &format!("JSON inválido: {}", e)),
            };
            let texto = match documento.campo("texto").and_then(|v| v.como_texto()) {
                Some(t) => t.to_string(),
                None => {
                    return erro(
                        400,
                        "corpo esperado: {\"texto\": \"<crontab>\", \"referencia\": \"AAAA-MM-DDTHH:MM\" (opcional)}",
                    )
                }
            };
            if texto.len() > 1_000_000 {
                return erro(400, "texto grande demais (limite de 1 MB)");
            }
            let referencia = match documento.campo("referencia") {
                None | Some(Valor::Nulo) => referencia_exemplo(),
                Some(v) => match v.como_texto() {
                    Some(s) => match Momento::analisar(s) {
                        Ok(m) => m,
                        Err(e) => return erro(400, &e),
                    },
                    None => return erro(400, "referencia deve ser texto AAAA-MM-DDTHH:MM"),
                },
            };
            json_resposta(200, auditoria_para_json(&auditar(&texto, &referencia)))
        }
        (_, "/") | (_, "/api/saude") | (_, "/api/exemplo") | (_, "/api/auditar") => {
            erro(405, "método não permitido nesta rota")
        }
        _ => erro(404, "rota desconhecida"),
    }
}

/// Sobe o servidor em 127.0.0.1:4180 (bloqueante).
pub fn servir() -> Result<(), String> {
    let ouvinte = TcpListener::bind((crate::ENDERECO, crate::PORTA))
        .map_err(|e| format!("não consegui escutar em {}:{}: {}", crate::ENDERECO, crate::PORTA, e))?;
    println!(
        "{} · {} — torre em http://{}:{} (Ctrl+C para parar)",
        crate::NOME,
        crate::SLOGAN,
        crate::ENDERECO,
        crate::PORTA
    );
    for fluxo in ouvinte.incoming() {
        match fluxo {
            Ok(fluxo) => {
                std::thread::spawn(move || {
                    let _ = atender(fluxo);
                });
            }
            Err(_) => continue,
        }
    }
    Ok(())
}

fn atender(mut fluxo: TcpStream) -> std::io::Result<()> {
    let _ = fluxo.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut dados: Vec<u8> = Vec::new();
    let mut pedaco = [0u8; 8192];
    let mut cabecalho_fim: Option<usize> = None;
    let mut tamanho_corpo = 0usize;
    loop {
        let lidos = fluxo.read(&mut pedaco)?;
        if lidos == 0 {
            break;
        }
        dados.extend_from_slice(&pedaco[..lidos]);
        if cabecalho_fim.is_none() {
            if let Some(pos) = encontrar(&dados, b"\r\n\r\n") {
                cabecalho_fim = Some(pos + 4);
                let cabecalho = String::from_utf8_lossy(&dados[..pos]).to_lowercase();
                for linha in cabecalho.lines() {
                    if let Some(valor) = linha.strip_prefix("content-length:") {
                        tamanho_corpo = valor.trim().parse().unwrap_or(0);
                    }
                }
                if tamanho_corpo > 2_000_000 {
                    let resposta = erro(400, "corpo grande demais");
                    return escrever(&mut fluxo, &resposta);
                }
            } else if dados.len() > 64_000 {
                let resposta = erro(400, "cabeçalho grande demais");
                return escrever(&mut fluxo, &resposta);
            }
        }
        if let Some(fim) = cabecalho_fim {
            if dados.len() >= fim + tamanho_corpo {
                break;
            }
        }
    }
    let texto = String::from_utf8_lossy(&dados).to_string();
    let primeira = texto.lines().next().unwrap_or("").to_string();
    let mut partes = primeira.split_whitespace();
    let metodo = partes.next().unwrap_or("GET").to_string();
    let caminho = partes.next().unwrap_or("/").to_string();
    let corpo = match encontrar(&dados, b"\r\n\r\n") {
        Some(pos) => String::from_utf8_lossy(&dados[pos + 4..]).to_string(),
        None => String::new(),
    };
    let resposta = tratar(&metodo, &caminho, &corpo);
    escrever(&mut fluxo, &resposta)
}

fn encontrar(dados: &[u8], agulha: &[u8]) -> Option<usize> {
    dados
        .windows(agulha.len())
        .position(|janela| janela == agulha)
}

fn escrever(fluxo: &mut TcpStream, resposta: &Resposta) -> std::io::Result<()> {
    let razao = match resposta.status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "OK",
    };
    let cabecalho = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        resposta.status,
        razao,
        resposta.tipo,
        resposta.corpo.len()
    );
    fluxo.write_all(cabecalho.as_bytes())?;
    fluxo.write_all(resposta.corpo.as_bytes())?;
    fluxo.flush()
}

/// A página: uma torre de sino / relógio de estação. O mostrador analógico
/// de 24 horas é desenhado em SVG pelo JavaScript da página a partir da
/// API; o sino balança com animação CSS; as cordas descem pelas laterais;
/// o livro de registro (à esquerda) recebe o crontab e a placa de pedra
/// (à direita) grava os achados. Sem CDN, fontes do sistema.
pub fn pagina() -> String {
    let exemplo_escapado = CRONTAB_EXEMPLO
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    PAGINA.replace("<!--CRONTAB_EXEMPLO-->", &exemplo_escapado)
}

const PAGINA: &str = r##"<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ARA 418 — Sino · Cada badalada na hora certa</title>
<style>
  * { box-sizing: border-box; }
  body { margin:0; font-family: Georgia, "Times New Roman", serif; color:#2e2a23;
    background: linear-gradient(#b9cdd6 0 55%, #8fa58f 55% 72%, #6d7f63 72% 100%);
    min-height:100vh; }
  .ceu { position:relative; overflow:hidden; }
  .nuvem { position:absolute; background:rgba(255,255,255,.75); border-radius:999px;
    width:170px; height:34px; }
  .nuvem::before,.nuvem::after{content:"";position:absolute;background:inherit;border-radius:50%;}
  .nuvem::before{width:64px;height:64px;left:22px;top:-30px;}
  .nuvem::after{width:46px;height:46px;right:20px;top:-20px;}
  .cena { display:flex; gap:18px; align-items:flex-start; justify-content:center;
    padding:26px 16px 34px; flex-wrap:wrap; position:relative; }
  /* ---- livro de registro (entrada) ---- */
  .livro { width:340px; max-width:94vw; background:#f7efdb; border:3px solid #6d4c2f;
    border-radius:4px 14px 14px 4px; box-shadow:6px 8px 0 rgba(46,42,35,.25);
    padding:16px 16px 14px 26px; position:relative; }
  .livro::before{content:"";position:absolute;left:10px;top:0;bottom:0;width:2px;
    background:repeating-linear-gradient(#b08d57 0 10px, transparent 10px 22px);}
  .livro h1{font-size:25px;margin:0 0 2px;}
  .livro .slogan{font-style:italic;color:#6b6252;margin:0 0 10px;}
  .livro label{font-size:13px;letter-spacing:.04em;text-transform:uppercase;color:#6d4c2f;}
  .livro textarea{width:100%;height:250px;margin:6px 0 10px;padding:9px;resize:vertical;
    font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12px;line-height:1.45;
    background:repeating-linear-gradient(#fffdf4 0 21px,#e7dcc0 21px 22px);
    border:1px solid #c9b98f;border-radius:3px;color:#2e2a23;}
  .livro input[type=text]{width:100%;padding:7px 9px;margin:4px 0 12px;
    font-family:ui-monospace,Menlo,Consolas,monospace;font-size:13px;
    border:1px solid #c9b98f;border-radius:3px;background:#fffdf4;}
  .corda-botao{width:100%;padding:11px;border:0;border-radius:999px;cursor:pointer;
    background:#7a3f21;color:#f7efdb;font-family:inherit;font-size:16px;
    box-shadow:0 3px 0 #532a14;}
  .corda-botao:active{transform:translateY(2px);box-shadow:0 1px 0 #532a14;}
  .livro .nota{font-size:12.5px;color:#6b6252;line-height:1.5;margin:10px 0 0;}
  /* ---- a torre ---- */
  .torre{width:360px;max-width:94vw;text-align:center;position:relative;}
  .telhado{width:0;height:0;margin:0 auto;border-left:118px solid transparent;
    border-right:118px solid transparent;border-bottom:96px solid #4a4a52;position:relative;}
  .telhado::after{content:"";position:absolute;left:-6px;top:-52px;width:12px;height:54px;
    background:#2e2a23;}
  .cata-vento{position:absolute;left:50%;top:-74px;transform:translateX(-50%);
    font-size:22px;color:#2e2a23;}
  .sineira{background:#5b564c;border:4px solid #3c3831;border-bottom:0;padding:10px 0 4px;
    position:relative;overflow:hidden;}
  .arco{width:170px;height:150px;margin:0 auto;background:#241f1a;
    border-radius:85px 85px 0 0;position:relative;overflow:hidden;}
  .sino{position:absolute;left:50%;top:8px;transform-origin:50% 0;
    animation:balanco 3.2s ease-in-out infinite;}
  @keyframes balanco{0%,100%{transform:translateX(-50%) rotate(9deg);}
    50%{transform:translateX(-50%) rotate(-9deg);}}
  .corpo-torre{background:
      repeating-linear-gradient(0deg, transparent 0 26px, rgba(60,56,49,.55) 26px 29px),
      repeating-linear-gradient(90deg, transparent 0 44px, rgba(60,56,49,.4) 44px 47px),
      #8d8578;
    border:4px solid #3c3831;padding:16px 12px 18px;position:relative;}
  .corda{position:absolute;top:0;bottom:64px;width:5px;border-radius:3px;
    background:repeating-linear-gradient(#a9834f 0 7px,#8a6a3c 7px 14px);}
  .corda.esq{left:14px;} .corda.dir{right:14px;}
  .corda::after{content:"";position:absolute;left:50%;bottom:-16px;transform:translateX(-50%);
    width:17px;height:17px;border-radius:50%;background:#7a3f21;border:2px solid #532a14;}
  .mostrador{width:286px;max-width:88%;height:auto;display:block;margin:0 auto;}
  .janela{width:52px;height:78px;margin:14px auto 0;background:#2c3540;
    border:3px solid #3c3831;border-radius:26px 26px 0 0;position:relative;}
  .janela::before{content:"";position:absolute;left:50%;top:0;bottom:0;width:3px;background:#3c3831;}
  .janela::after{content:"";position:absolute;top:50%;left:0;right:0;height:3px;background:#3c3831;}
  .porta{width:86px;height:118px;margin:16px auto 0;background:#5d3d24;
    border:4px solid #3c3831;border-radius:43px 43px 0 0;position:relative;
    background-image:repeating-linear-gradient(90deg,transparent 0 18px,rgba(0,0,0,.28) 18px 20px);}
  .porta::after{content:"";position:absolute;right:12px;top:56px;width:11px;height:11px;
    border-radius:50%;background:#c9a227;}
  .base{height:22px;background:#6f695e;border:4px solid #3c3831;border-top:0;}
  .chao{height:14px;background:#57684e;border-radius:50%;margin:6px -30px 0;
    box-shadow:0 4px 0 rgba(46,42,35,.2);}
  /* ---- placa de pedra (resultados) ---- */
  .placa{width:380px;max-width:94vw;background:#7d776b;color:#f3ead8;
    border:4px solid #57534a;border-radius:10px 10px 4px 4px;
    box-shadow:inset 0 0 0 3px rgba(243,234,216,.18), 6px 8px 0 rgba(46,42,35,.25);
    padding:16px 18px;position:relative;}
  .placa::before,.placa::after{content:"";position:absolute;top:10px;width:12px;height:12px;
    border-radius:50%;background:#4a463f;box-shadow:inset 0 2px 2px rgba(0,0,0,.6);}
  .placa::before{left:12px;} .placa::after{right:12px;}
  .placa h2{margin:4px 0 4px;font-size:20px;text-align:center;letter-spacing:.03em;}
  .placa .resumo{text-align:center;font-size:14px;line-height:1.55;margin:0 0 12px;
    border-bottom:1px solid rgba(243,234,216,.35);padding-bottom:10px;}
  .placa ul{list-style:none;margin:0;padding:0;font-size:13.5px;line-height:1.5;}
  .placa li{padding:6px 0;border-bottom:1px dotted rgba(243,234,216,.3);}
  .placa li:last-child{border-bottom:0;}
  .placa .erro{color:#ffb59d;} .placa .aviso{color:#ffe1a8;} .placa .info{color:#cfe3d4;}
  .placa code{font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12px;}
  .placa .proximas{margin-top:12px;border-top:1px solid rgba(243,234,216,.35);padding-top:10px;}
  .placa .proximas h3{margin:0 0 6px;font-size:15px;text-align:center;}
  footer{text-align:center;color:#33402f;font-size:13px;padding:0 16px 22px;}
</style>
</head>
<body>
<div class="ceu">
  <div class="nuvem" style="left:6%;top:34px"></div>
  <div class="nuvem" style="right:8%;top:70px;transform:scale(.7)"></div>
  <main class="cena">
    <section class="livro" aria-label="Livro de registro do sineiro">
      <h1>ARA 418 — Sino</h1>
      <p class="slogan">Cada badalada na hora certa</p>
      <label for="crontab">Livro de registro — cole o crontab</label>
      <textarea id="crontab" spellcheck="false"><!--CRONTAB_EXEMPLO--></textarea>
      <label for="referencia">Referência (AAAA-MM-DDTHH:MM)</label>
      <input type="text" id="referencia" value="2026-01-05T00:00">
      <button class="corda-botao" id="auditar" type="button">🔔 Puxar a corda e auditar</button>
      <p class="nota">O Sino só lê e conta: nunca instala, edita ou executa tarefa.
      Horários de parede, sem fuso — como o cron os vê no relógio local.
      Tudo fica nesta máquina (127.0.0.1:4180).</p>
    </section>

    <section class="torre" aria-label="Torre do sino">
      <div class="telhado"><div class="cata-vento">✦</div></div>
      <div class="sineira">
        <div class="arco">
          <svg class="sino" width="120" height="132" viewBox="0 0 120 132" aria-hidden="true">
            <rect x="14" y="2" width="92" height="12" rx="4" fill="#4a3421"/>
            <path d="M60 14 C40 14 34 34 33 58 C32 82 26 96 16 104 L104 104 C94 96 88 82 87 58 C86 34 80 14 60 14 Z"
              fill="#b8862e" stroke="#7c5a18" stroke-width="3"/>
            <path d="M44 30 C40 48 39 74 34 94" fill="none" stroke="#e3b959" stroke-width="5" stroke-linecap="round"/>
            <rect x="12" y="104" width="96" height="10" rx="5" fill="#966f22"/>
            <circle cx="60" cy="124" r="8" fill="#5b564c"/>
          </svg>
        </div>
      </div>
      <div class="corpo-torre">
        <div class="corda esq"></div><div class="corda dir"></div>
        <svg class="mostrador" id="mostrador" viewBox="0 0 300 300" role="img"
             aria-label="Mostrador analógico de 24 horas com as marcas das tarefas"></svg>
        <div class="janela"></div>
        <div class="porta"></div>
      </div>
      <div class="base"></div>
      <div class="chao"></div>
    </section>

    <section class="placa" aria-label="Placa de pedra com os achados">
      <h2>Placa do sineiro</h2>
      <p class="resumo" id="resumo">Puxando a corda…</p>
      <ul id="achados"></ul>
      <div class="proximas">
        <h3>Próximas badaladas</h3>
        <ul id="proximas"></ul>
      </div>
    </section>
  </main>
  <footer>Auditor local de cron · Rust sem crates · o mostrador marca 24 horas
  (0 no topo, sentido horário) e cada ponto é um horário de tarefa.</footer>
</div>
<script>
"use strict";
const NS = "http://www.w3.org/2000/svg";
function el(nome, attrs) {
  const e = document.createElementNS(NS, nome);
  for (const k in attrs) e.setAttribute(k, attrs[k]);
  return e;
}
function desenharMostrador(auditoria) {
  const svg = document.getElementById("mostrador");
  svg.textContent = "";
  const cx = 150, cy = 150;
  svg.appendChild(el("circle", {cx, cy, r:146, fill:"#3c3831"}));
  svg.appendChild(el("circle", {cx, cy, r:136, fill:"#f3ead8", stroke:"#a96f2c", "stroke-width":3}));
  // Anel da madrugada (00h-04h) em bronze translúcido: janela DST.
  const a0 = -Math.PI/2, a1 = a0 + (4/24)*2*Math.PI;
  const p = (a,r)=>[cx+r*Math.cos(a), cy+r*Math.sin(a)];
  const [x0,y0]=p(a0,128), [x1,y1]=p(a1,128);
  svg.appendChild(el("path", {d:`M ${cx} ${cy} L ${x0} ${y0} A 128 128 0 0 1 ${x1} ${y1} Z`,
    fill:"rgba(169,111,44,.20)"}));
  for (let h=0; h<24; h++) {
    const a = -Math.PI/2 + (h/24)*2*Math.PI;
    const [tx1,ty1]=p(a,120), [tx2,ty2]=p(a, h%6===0?104:112);
    svg.appendChild(el("line", {x1:tx1,y1:ty1,x2:tx2,y2:ty2,stroke:"#2e2a23",
      "stroke-width": h%6===0?4:2}));
    const [nx,ny]=p(a,90);
    const t = el("text", {x:nx, y:ny+5, "text-anchor":"middle",
      "font-family":"Georgia, serif", "font-size": h%6===0?17:12, fill:"#2e2a23"});
    t.textContent = String(h);
    svg.appendChild(t);
  }
  // Marcas das tarefas: um ponto por (hora, minuto) de cada tarefa válida.
  const cores = ["#7a3f21","#3f6b5c","#a96f2c","#5b4a8a","#8a2f3c","#2f5d8a"];
  (auditoria.tarefas||[]).forEach((tarefa, i) => {
    if (tarefa.erro || tarefa.impossivel || tarefa.reboot) return;
    const cor = cores[i % cores.length];
    tarefa.horas.forEach(h => tarefa.minutos.forEach(m => {
      const a = -Math.PI/2 + ((h + m/60)/24)*2*Math.PI;
      const [mx,my]=p(a,128);
      const ponto = el("circle", {cx:mx, cy:my, r:4.5, fill:cor, stroke:"#f3ead8", "stroke-width":1.2});
      const titulo = el("title", {});
      titulo.textContent = "linha "+tarefa.linha+": "+tarefa.expressao+" "+tarefa.comando;
      ponto.appendChild(titulo);
      svg.appendChild(ponto);
    }));
  });
  // Ponteiros da referência.
  const ref = auditoria.referencia || "2026-01-05T00:00";
  const hh = parseInt(ref.slice(11,13),10), mm = parseInt(ref.slice(14,16),10);
  const angH = -Math.PI/2 + ((hh + mm/60)/24)*2*Math.PI;
  const angM = -Math.PI/2 + (mm/60)*2*Math.PI;
  const [hx,hy]=p(angH,72), [mx2,my2]=p(angM,102);
  svg.appendChild(el("line", {x1:cx,y1:cy,x2:hx,y2:hy,stroke:"#2e2a23","stroke-width":7,"stroke-linecap":"round"}));
  svg.appendChild(el("line", {x1:cx,y1:cy,x2:mx2,y2:my2,stroke:"#7a3f21","stroke-width":4,"stroke-linecap":"round"}));
  svg.appendChild(el("circle", {cx, cy, r:8, fill:"#a96f2c", stroke:"#2e2a23", "stroke-width":2}));
}
function mostrar(auditoria) {
  desenharMostrador(auditoria);
  const r = auditoria.resumo;
  document.getElementById("resumo").textContent =
    r.tarefas+" tarefas · "+r.agendadas+" agendadas · "+r.invalidas+" inválida(s) · "+
    r.impossiveis+" impossível(is) · "+r.sem_comentario+" sem comentário · "+
    r.eventos_7d+" eventos em 7 dias · "+r.minutos_com_colisao+" minuto(s) com colisão · "+
    r.no_minuto_zero+" no minuto 0";
  const lista = document.getElementById("achados");
  lista.textContent = "";
  auditoria.achados.forEach(a => {
    const li = document.createElement("li");
    li.className = a.severidade;
    li.textContent = "["+a.severidade+"] "+a.mensagem;
    lista.appendChild(li);
  });
  const prox = document.getElementById("proximas");
  prox.textContent = "";
  auditoria.tarefas.forEach(t => {
    const li = document.createElement("li");
    const quando = t.erro ? "erro: "+t.erro
      : t.reboot ? "@reboot (sem horário)"
      : t.proximas.length ? t.proximas[0].replace("T"," ")
      : "nunca (impossível)";
    li.textContent = "linha "+t.linha+" · "+t.expressao+" → "+quando+" · "+t.comando;
    prox.appendChild(li);
  });
}
async function auditar() {
  const texto = document.getElementById("crontab").value;
  const referencia = document.getElementById("referencia").value.trim();
  const resumo = document.getElementById("resumo");
  try {
    const resp = await fetch("/api/auditar", {method:"POST",
      headers:{"Content-Type":"application/json"},
      body: JSON.stringify({texto, referencia})});
    const dados = await resp.json();
    if (!resp.ok) { resumo.textContent = "Erro: "+(dados.erro||resp.status); return; }
    mostrar(dados);
  } catch (e) { resumo.textContent = "Sem resposta da torre: "+e; }
}
document.getElementById("auditar").addEventListener("click", auditar);
auditar();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn rotas_e_status() {
        assert_eq!(tratar("GET", "/", "").status, 200);
        assert_eq!(tratar("GET", "/api/saude", "").status, 200);
        assert_eq!(tratar("GET", "/api/exemplo", "").status, 200);
        assert_eq!(tratar("GET", "/nao-existe", "").status, 404);
        assert_eq!(tratar("DELETE", "/api/exemplo", "").status, 405);
        assert_eq!(tratar("GET", "/api/auditar", "").status, 405);
        assert_eq!(tratar("POST", "/api/auditar", "{quebrado").status, 400);
        assert_eq!(tratar("POST", "/api/auditar", "{}").status, 400);
        assert_eq!(
            tratar(
                "POST",
                "/api/auditar",
                "{\"texto\":\"0 2 * * * /usr/bin/a\\n\",\"referencia\":\"2026-02-30T00:00\"}"
            )
            .status,
            400
        );
        let ok = tratar(
            "POST",
            "/api/auditar",
            "{\"texto\":\"# dono: a\\n0 2 * * * /usr/bin/a\\n\"}",
        );
        assert_eq!(ok.status, 200);
        assert!(ok.corpo.contains("\"2026-01-05T02:00\""));
    }

    #[test]
    fn pagina_tem_torre_e_mostrador() {
        let pagina = pagina();
        assert!(pagina.contains("mostrador"));
        assert!(pagina.contains("balanco"));
        assert!(pagina.contains("ARA 418 — Sino"));
        assert!(!pagina.contains("http://cdn"));
        assert!(!pagina.contains("https://cdn"));
    }
}

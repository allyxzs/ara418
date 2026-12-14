//! ARA 418 — Sino.
//!
//! Auditor local de cron/agendamentos: lê crontabs, expande as próximas
//! execuções, detecta colisões no mesmo minuto, horários impossíveis,
//! campos inválidos, tarefas sem comentário/dono, concentração na virada
//! da hora e riscos de fuso/DST. Nunca instala nem executa tarefas.
//!
//! Tudo roda na máquina do usuário, só com a biblioteca padrão do Rust:
//! nenhuma crate externa, nenhuma chamada de rede. O servidor web escuta
//! apenas em `127.0.0.1:4180`.

pub mod exemplo;
pub mod grafico;
pub mod json;
pub mod nucleo;
pub mod web;

/// Porta local da interface web.
pub const PORTA: u16 = 4180;
/// Endereço de escuta — sempre e somente o loopback.
pub const ENDERECO: &str = "127.0.0.1";
/// Nome do agente.
pub const NOME: &str = "ARA 418 — Sino";
/// Slogan do agente.
pub const SLOGAN: &str = "Cada badalada na hora certa";

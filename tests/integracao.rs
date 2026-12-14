//! Testes de integração do ARA 418 — Sino: núcleo, API e gráfico.

use ara418::exemplo::{exemplo, referencia_exemplo, texto_demo, CRONTAB_EXEMPLO};
use ara418::grafico::grafico_svg;
use ara418::json::analisar;
use ara418::nucleo::{analisar_expressao, auditar, Momento};
use ara418::web::tratar;

#[test]
fn demo_e_deterministica_e_tem_ancoras() {
    let demo = texto_demo();
    assert_eq!(demo, texto_demo());
    assert!(demo.contains("ARA 418 — Sino · Cada badalada na hora certa"));
    assert!(demo.contains("10 no total · 8 agendadas · 1 inválida(s) · 1 impossível(is) · 2 sem comentário"));
    assert!(demo.contains("706 eventos · 7 minuto(s) com colisão · 5 tarefa(s) no minuto 0"));
    assert!(demo.contains("2026-01-05 02:00 (segunda-feira) — linhas 6, 8, 9"));
    assert!(demo.contains("2028-02-29 00:00"));
}

#[test]
fn auditoria_do_exemplo() {
    let a = auditar(CRONTAB_EXEMPLO, &referencia_exemplo());
    assert_eq!(a, exemplo());
    assert_eq!(a.contar("erro"), 2); // campo inválido + horário impossível
    assert!(a.achados.iter().any(|x| x.tipo == "virada-da-hora"));
    assert!(a.achados.iter().any(|x| x.tipo == "colisao"));
    assert!(a.achados.iter().any(|x| x.tipo == "percentual"));
    assert!(a.achados.iter().any(|x| x.tipo == "dst"));
    assert!(a.achados.iter().any(|x| x.tipo == "fuso"));
}

#[test]
fn regra_do_ou_e_apelidos() {
    // 1º de janeiro OU segunda-feira: de 2026-01-05 (segunda) dispara já.
    let expr = analisar_expressao(&["0", "9", "1", "*", "1"]).unwrap();
    let referencia = Momento::analisar("2026-01-05T00:00").unwrap();
    assert_eq!(expr.proximas(&referencia, 1)[0].texto(), "2026-01-05 09:00");
    let a = auditar("# dono: x\n@weekly /usr/bin/semanal\n@reboot /usr/bin/sobe\n", &referencia);
    assert_eq!(a.tarefas[0].proximas[0].texto(), "2026-01-11 00:00");
    assert!(a.tarefas[1].reboot);
    assert!(a.tarefas[1].proximas.is_empty());
}

#[test]
fn api_json_completa() {
    let resposta = tratar("GET", "/api/exemplo", "");
    assert_eq!(resposta.status, 200);
    let documento = analisar(&resposta.corpo).unwrap();
    assert_eq!(
        documento
            .campo("resumo")
            .and_then(|r| r.campo("eventos_7d")),
        Some(&ara418::json::Valor::inteiro(706))
    );
    assert_eq!(
        documento.campo("referencia").and_then(|v| v.como_texto()),
        Some("2026-01-05T00:00")
    );

    let post = tratar(
        "POST",
        "/api/auditar",
        "{\"texto\":\"0 2 * * * /usr/bin/a\\n0 2 * * * /usr/bin/b\\n\",\"referencia\":\"2026-06-01T00:00\"}",
    );
    assert_eq!(post.status, 200);
    let documento = analisar(&post.corpo).unwrap();
    assert_eq!(
        documento
            .campo("resumo")
            .and_then(|r| r.campo("minutos_com_colisao")),
        Some(&ara418::json::Valor::inteiro(7))
    );
}

#[test]
fn grafico_byte_a_byte() {
    let esperado = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/grafico.svg"
    ))
    .unwrap();
    assert_eq!(grafico_svg(&exemplo()), esperado);
    assert!(esperado.contains("tarefas por hora do dia"));
}

#[test]
fn arquivo_vazio_e_linhas_estranhas() {
    let referencia = referencia_exemplo();
    let vazio = auditar("", &referencia);
    assert_eq!(vazio.tarefas.len(), 0);
    assert!(vazio.achados.iter().any(|x| x.tipo == "vazio"));
    let estranho = auditar("TZ=America/Sao_Paulo\n0 2 * *\n@desconhecido /usr/bin/x\n", &referencia);
    assert_eq!(estranho.fuso_declarado.as_deref(), Some("America/Sao_Paulo"));
    assert_eq!(estranho.invalidas(), 2);
}

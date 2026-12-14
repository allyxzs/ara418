//! `assets/grafico.svg` gerado pelo código: tarefas distintas que tocam
//! cada hora do dia, no exemplo embutido. Saída determinística, conferida
//! byte a byte nos testes e no CI.

use crate::nucleo::Auditoria;

fn escapar(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn grafico_svg(auditoria: &Auditoria) -> String {
    let por_hora = auditoria.tarefas_por_hora();
    let maximo = por_hora.iter().copied().max().unwrap_or(0).max(1);
    // Tela 880×420; área de barras x 70..850, base y=340, topo y=90.
    let largura_barra = 780.0 / 24.0;
    let mut s = String::new();
    s.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"880\" height=\"420\" viewBox=\"0 0 880 420\">\n");
    s.push_str("<rect width=\"880\" height=\"420\" fill=\"#f3ead8\"/>\n");
    s.push_str(&format!(
        "<text x=\"70\" y=\"44\" font-family=\"Georgia, serif\" font-size=\"24\" fill=\"#2e2a23\">{}</text>\n",
        escapar("ARA 418 — Sino · tarefas por hora do dia")
    ));
    s.push_str(&format!(
        "<text x=\"70\" y=\"68\" font-family=\"Georgia, serif\" font-size=\"14\" fill=\"#6b6252\">{}</text>\n",
        escapar(&format!(
            "exemplo embutido · referência {} · {} tarefas agendadas · {} no minuto 0",
            auditoria.referencia.texto(),
            auditoria.validas(),
            auditoria.no_minuto_zero()
        ))
    ));
    // Linhas de grade horizontais.
    for nivel in 0..=maximo {
        let y = 340.0 - (nivel as f64 / maximo as f64) * 250.0;
        s.push_str(&format!(
            "<line x1=\"70\" y1=\"{:.1}\" x2=\"850\" y2=\"{:.1}\" stroke=\"#d8cbb0\" stroke-width=\"1\"/>\n",
            y, y
        ));
        s.push_str(&format!(
            "<text x=\"60\" y=\"{:.1}\" text-anchor=\"end\" font-family=\"monospace\" font-size=\"12\" fill=\"#6b6252\">{}</text>\n",
            y + 4.0,
            nivel
        ));
    }
    for (hora, &quantidade) in por_hora.iter().enumerate() {
        let x = 70.0 + hora as f64 * largura_barra;
        let altura = (quantidade as f64 / maximo as f64) * 250.0;
        let y = 340.0 - altura;
        // Madrugada (janela DST) em bronze; resto em verde-pátina.
        let cor = if hora <= 3 { "#a96f2c" } else { "#3f6b5c" };
        if quantidade > 0 {
            s.push_str(&format!(
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\"/>\n",
                x + 3.0,
                y,
                largura_barra - 6.0,
                altura,
                cor
            ));
            s.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-family=\"monospace\" font-size=\"12\" fill=\"#2e2a23\">{}</text>\n",
                x + largura_barra / 2.0,
                y - 6.0,
                quantidade
            ));
        }
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"362\" text-anchor=\"middle\" font-family=\"monospace\" font-size=\"11\" fill=\"#6b6252\">{:02}</text>\n",
            x + largura_barra / 2.0,
            hora
        ));
    }
    s.push_str("<line x1=\"70\" y1=\"340\" x2=\"850\" y2=\"340\" stroke=\"#2e2a23\" stroke-width=\"2\"/>\n");
    s.push_str(&format!(
        "<text x=\"70\" y=\"392\" font-family=\"Georgia, serif\" font-size=\"13\" fill=\"#6b6252\">{}</text>\n",
        escapar("bronze: madrugada 00h–03h (janela de transição de horário de verão) · verde: resto do dia")
    ));
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::exemplo::exemplo;

    #[test]
    fn grafico_confere_com_o_arquivo() {
        let esperado = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/grafico.svg"
        ))
        .expect("assets/grafico.svg deve existir");
        assert_eq!(grafico_svg(&exemplo()), esperado);
    }

    #[test]
    fn tarefas_por_hora_do_exemplo() {
        let por_hora = exemplo().tarefas_por_hora();
        // 00h: bissexto + @daily + healthcheck = 3
        assert_eq!(por_hora[0], 3);
        // 02h: backup + relatório + limpeza + healthcheck = 4 (o pico)
        assert_eq!(por_hora[2], 4);
        assert_eq!(por_hora.iter().copied().max(), Some(4));
    }
}

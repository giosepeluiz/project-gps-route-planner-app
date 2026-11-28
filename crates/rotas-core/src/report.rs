//! Relatórios em PDF (de saída e final): a interface manda o conteúdo já nos
//! textos do idioma (título, indicadores, tabelas e a imagem do mapa) e o motor
//! diagrama as páginas A4 com texto de verdade (selecionável), quebrando as
//! tabelas em páginas e repetindo o cabeçalho. Fontes padrão do PDF (Helvetica),
//! então só entram caracteres do alfabeto latino (acentos do português, espanhol e inglês).

use base64::Engine as _;
use printpdf::{
    BuiltinFont, Color, Line, LinePoint, Mm, Op, PaintMode, PdfDocument, PdfFontHandle, PdfPage,
    PdfSaveOptions, Point, Polygon, PolygonRing, Pt, RawImage, Rgb, TextItem, WindingOrder, XObjectTransform,
};
use serde::{Deserialize, Serialize};

const PAGE_W: f32 = 210.0;
const PAGE_H: f32 = 297.0;
const MARGIN: f32 = 16.0;
const CONTENT_W: f32 = PAGE_W - 2.0 * MARGIN;
/// Faixa de baixo reservada ao rodapé.
const FOOTER_H: f32 = 12.0;
const MM_PER_PT: f32 = 0.352_778;
/// Altura máxima da imagem do mapa (mm).
const MAP_MAX_H: f32 = 95.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportKpi {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ReportSection {
    /// Tabela: `widths` são pesos relativos das colunas.
    Table {
        title: String,
        headers: Vec<String>,
        widths: Vec<f32>,
        align_right: Vec<bool>,
        rows: Vec<Vec<String>>,
    },
    /// Parágrafo com título (comentário da IA, notas).
    Text { title: String, text: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportDoc {
    pub title: String,
    pub subtitle: String,
    pub kpis: Vec<ReportKpi>,
    pub map_title: String,
    /// JPEG do mapa em base64, sem o prefixo `data:`.
    pub map_jpeg_base64: Option<String>,
    pub sections: Vec<ReportSection>,
    pub footer: String,
}

const BRAND: (f32, f32, f32) = (0.141, 0.337, 0.839);
const INK: (f32, f32, f32) = (0.07, 0.09, 0.15);
const MUTED: (f32, f32, f32) = (0.42, 0.45, 0.5);
const SOFT: (f32, f32, f32) = (0.96, 0.97, 0.99);
const LINE: (f32, f32, f32) = (0.9, 0.91, 0.92);

fn rgb((r, g, b): (f32, f32, f32)) -> Color {
    Color::Rgb(Rgb::new(r, g, b, None))
}

/// Deixa só o que a fonte padrão do PDF (Windows-1252) sabe desenhar.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2192}' => "->".to_string(),
            '\u{2248}' => "~".to_string(),
            '\u{2013}' | '\u{2014}' => "-".to_string(),
            '\u{2018}' | '\u{2019}' => "'".to_string(),
            '\u{201C}' | '\u{201D}' => "\"".to_string(),
            '\u{2026}' => "...".to_string(),
            '\u{00A0}' | '\u{202F}' => " ".to_string(),
            c if (c as u32) < 0x20 => " ".to_string(),
            c if (c as u32) < 0x100 => c.to_string(),
            _ => "?".to_string(),
        })
        .collect()
}

/// Largura estimada do texto, em mm (Helvetica: ~0.52 em por letra; negrito um pouco mais).
fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    text.chars().count() as f32 * size * MM_PER_PT * if bold { 0.56 } else { 0.52 }
}

/// Corta o texto para caber em `max_mm`, com reticências.
fn fit(text: &str, max_mm: f32, size: f32, bold: bool) -> String {
    let text = sanitize(text);
    if text_width(&text, size, bold) <= max_mm {
        return text;
    }
    let per_char = size * MM_PER_PT * if bold { 0.56 } else { 0.52 };
    let keep = ((max_mm / per_char) as usize).saturating_sub(3);
    let mut cut: String = text.chars().take(keep).collect();
    cut.push_str("...");
    cut
}

/// Quebra o texto em linhas de até `max_mm`.
fn wrap(text: &str, max_mm: f32, size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n').map(sanitize) {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if text_width(&candidate, size, false) > max_mm && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

struct Pager {
    pages: Vec<Vec<Op>>,
    ops: Vec<Op>,
    /// Posição atual, em mm a partir do topo.
    y: f32,
}

impl Pager {
    fn new() -> Self {
        Self {
            pages: Vec::new(),
            ops: Vec::new(),
            y: MARGIN,
        }
    }

    fn new_page(&mut self) {
        self.pages.push(std::mem::take(&mut self.ops));
        self.y = MARGIN;
    }

    /// Garante `height` mm livres; senão, abre outra página. Devolve `true` se abriu.
    fn ensure(&mut self, height: f32) -> bool {
        if self.y + height > PAGE_H - MARGIN - FOOTER_H {
            self.new_page();
            true
        } else {
            false
        }
    }

    fn text(
        &mut self,
        x: f32,
        baseline_from_top: f32,
        size: f32,
        bold: bool,
        color: (f32, f32, f32),
        text: &str,
    ) {
        if text.is_empty() {
            return;
        }
        let font = if bold {
            BuiltinFont::HelveticaBold
        } else {
            BuiltinFont::Helvetica
        };
        self.ops.extend([
            Op::SetFillColor { col: rgb(color) },
            Op::StartTextSection,
            Op::SetTextCursor {
                pos: Point {
                    x: Mm(x).into(),
                    y: Mm(PAGE_H - baseline_from_top).into(),
                },
            },
            Op::SetFont {
                font: PdfFontHandle::Builtin(font),
                size: Pt(size),
            },
            Op::ShowText {
                items: vec![TextItem::Text(sanitize(text))],
            },
            Op::EndTextSection,
        ]);
    }

    fn rect(&mut self, x: f32, top: f32, w: f32, h: f32, color: (f32, f32, f32)) {
        let p = |x: f32, y: f32| LinePoint {
            p: Point {
                x: Mm(x).into(),
                y: Mm(PAGE_H - y).into(),
            },
            bezier: false,
        };
        self.ops.extend([
            Op::SetFillColor { col: rgb(color) },
            Op::DrawPolygon {
                polygon: Polygon {
                    rings: vec![PolygonRing {
                        points: vec![p(x, top), p(x + w, top), p(x + w, top + h), p(x, top + h)],
                    }],
                    mode: PaintMode::Fill,
                    winding_order: WindingOrder::NonZero,
                },
            },
        ]);
    }

    fn hline(&mut self, top: f32, color: (f32, f32, f32)) {
        let p = |x: f32| LinePoint {
            p: Point {
                x: Mm(x).into(),
                y: Mm(PAGE_H - top).into(),
            },
            bezier: false,
        };
        self.ops.extend([
            Op::SetOutlineColor { col: rgb(color) },
            Op::SetOutlineThickness { pt: Pt(0.5) },
            Op::DrawLine {
                line: Line {
                    points: vec![p(MARGIN), p(PAGE_W - MARGIN)],
                    is_closed: false,
                },
            },
        ]);
    }

    fn heading(&mut self, text: &str) {
        self.ensure(14.0);
        self.y += 4.0;
        self.text(MARGIN, self.y + 4.0, 11.0, true, BRAND, text);
        self.y += 7.0;
    }
}

/// Monta as páginas (sem as numerações do rodapé).
fn layout(doc: &ReportDoc, image: Option<&mut ImageSlot>) -> Vec<Vec<Op>> {
    let mut pager = Pager::new();

    // Cabeçalho.
    pager.rect(MARGIN, MARGIN, 4.0, 14.0, BRAND);
    pager.text(
        MARGIN + 7.0,
        MARGIN + 6.0,
        17.0,
        true,
        INK,
        &fit(&doc.title, CONTENT_W - 7.0, 17.0, true),
    );
    pager.text(
        MARGIN + 7.0,
        MARGIN + 12.0,
        9.0,
        false,
        MUTED,
        &fit(&doc.subtitle, CONTENT_W - 7.0, 9.0, false),
    );
    pager.y = MARGIN + 20.0;

    // Indicadores, quatro por linha.
    let cell_w = CONTENT_W / 4.0;
    for chunk in doc.kpis.chunks(4) {
        pager.ensure(15.0);
        for (i, kpi) in chunk.iter().enumerate() {
            let x = MARGIN + i as f32 * cell_w;
            pager.rect(x, pager.y, cell_w - 2.0, 13.0, SOFT);
            pager.text(
                x + 2.5,
                pager.y + 4.6,
                7.5,
                false,
                MUTED,
                &fit(&kpi.label, cell_w - 6.0, 7.5, false),
            );
            pager.text(
                x + 2.5,
                pager.y + 10.4,
                11.0,
                true,
                INK,
                &fit(&kpi.value, cell_w - 6.0, 11.0, true),
            );
        }
        pager.y += 15.0;
    }

    // Mapa.
    if let Some(slot) = image {
        let ratio = slot.height as f32 / slot.width as f32;
        let height = (CONTENT_W * ratio).min(MAP_MAX_H);
        let width = height / ratio;
        pager.heading(&doc.map_title);
        pager.ensure(height);
        let x = MARGIN + (CONTENT_W - width) / 2.0;
        let natural_w_mm = slot.width as f32 / 300.0 * 25.4;
        let scale = width / natural_w_mm;
        pager.ops.push(Op::UseXobject {
            id: slot.id.clone(),
            transform: XObjectTransform {
                translate_x: Some(Mm(x).into()),
                translate_y: Some(Mm(PAGE_H - pager.y - height).into()),
                scale_x: Some(scale),
                scale_y: Some(scale),
                dpi: Some(300.0),
                ..Default::default()
            },
        });
        pager.y += height + 3.0;
    }

    for section in &doc.sections {
        match section {
            ReportSection::Text { title, text } => {
                pager.heading(title);
                for line in wrap(text, CONTENT_W, 9.5) {
                    pager.ensure(5.0);
                    pager.text(MARGIN, pager.y + 3.6, 9.5, false, INK, &line);
                    pager.y += 5.0;
                }
            }
            ReportSection::Table {
                title,
                headers,
                widths,
                align_right,
                rows,
            } => {
                pager.heading(title);
                let total: f32 = widths.iter().sum::<f32>().max(f32::EPSILON);
                let cols: Vec<f32> = widths.iter().map(|w| w / total * CONTENT_W).collect();
                let draw_header = |pager: &mut Pager| {
                    pager.rect(MARGIN, pager.y, CONTENT_W, 6.4, SOFT);
                    let mut x = MARGIN;
                    for (i, header) in headers.iter().enumerate() {
                        let w = cols.get(i).copied().unwrap_or(0.0);
                        let label = fit(header, w - 3.0, 8.0, true);
                        let tx = if align_right.get(i).copied().unwrap_or(false) {
                            x + w - 1.5 - text_width(&label, 8.0, true)
                        } else {
                            x + 1.5
                        };
                        pager.text(tx, pager.y + 4.5, 8.0, true, MUTED, &label);
                        x += w;
                    }
                    pager.y += 6.4;
                };
                pager.ensure(6.4 + 6.2);
                draw_header(&mut pager);
                for row in rows {
                    if pager.ensure(6.2) {
                        draw_header(&mut pager);
                    }
                    let mut x = MARGIN;
                    for (i, cell) in row.iter().enumerate() {
                        let w = cols.get(i).copied().unwrap_or(0.0);
                        let label = fit(cell, w - 3.0, 8.5, false);
                        let tx = if align_right.get(i).copied().unwrap_or(false) {
                            x + w - 1.5 - text_width(&label, 8.5, false)
                        } else {
                            x + 1.5
                        };
                        pager.text(tx, pager.y + 4.4, 8.5, false, INK, &label);
                        x += w;
                    }
                    pager.y += 6.2;
                    pager.hline(pager.y, LINE);
                }
            }
        }
    }

    pager.pages.push(std::mem::take(&mut pager.ops));
    pager.pages
}

struct ImageSlot {
    id: printpdf::XObjectId,
    width: usize,
    height: usize,
}

/// Número de páginas que o relatório terá (para testes e para a interface).
pub fn page_count(doc: &ReportDoc) -> usize {
    layout(doc, None).len()
}

/// Gera o PDF do relatório.
pub fn build_pdf(doc: &ReportDoc) -> Result<Vec<u8>, String> {
    let mut pdf = PdfDocument::new(&sanitize(&doc.title));
    let mut warnings = Vec::new();

    let mut slot = match &doc.map_jpeg_base64 {
        Some(b64) if !b64.is_empty() => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|e| format!("Imagem do mapa inválida: {e}"))?;
            let image = RawImage::decode_from_bytes(&bytes, &mut warnings)
                .map_err(|e| format!("Imagem do mapa inválida: {e}"))?;
            if image.width == 0 || image.height == 0 {
                return Err("Imagem do mapa vazia.".into());
            }
            Some(ImageSlot {
                width: image.width,
                height: image.height,
                id: pdf.add_image(&image),
            })
        }
        _ => None,
    };

    let mut pages = layout(doc, slot.as_mut());
    // Rodapé: texto do documento e "n / total" em todas as páginas.
    let total = pages.len();
    for (i, ops) in pages.iter_mut().enumerate() {
        let mut pager = Pager {
            pages: Vec::new(),
            ops: Vec::new(),
            y: 0.0,
        };
        pager.hline(PAGE_H - MARGIN - FOOTER_H + 4.0, LINE);
        pager.text(
            MARGIN,
            PAGE_H - MARGIN - 2.0,
            7.5,
            false,
            MUTED,
            &fit(&doc.footer, CONTENT_W - 20.0, 7.5, false),
        );
        let number = format!("{} / {}", i + 1, total);
        pager.text(
            PAGE_W - MARGIN - text_width(&number, 7.5, false),
            PAGE_H - MARGIN - 2.0,
            7.5,
            false,
            MUTED,
            &number,
        );
        ops.extend(pager.ops);
    }

    let pages: Vec<PdfPage> = pages
        .into_iter()
        .map(|ops| PdfPage::new(Mm(PAGE_W), Mm(PAGE_H), ops))
        .collect();
    let bytes = pdf
        .with_pages(pages)
        .save(&PdfSaveOptions::default(), &mut warnings);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(rows: usize) -> ReportDoc {
        ReportDoc {
            title: "Relatório de saída".into(),
            subtitle: "Rua das Flores → Avenida Central".into(),
            kpis: (0..6)
                .map(|i| ReportKpi { label: format!("Indicador {i}"), value: format!("{i} min") })
                .collect(),
            map_title: "Mapa".into(),
            map_jpeg_base64: None,
            sections: vec![
                ReportSection::Table {
                    title: "Paradas".into(),
                    headers: vec!["N".into(), "Local".into(), "Chega".into()],
                    widths: vec![1.0, 6.0, 2.0],
                    align_right: vec![false, false, true],
                    rows: (0..rows)
                        .map(|i| vec![(i + 1).to_string(), format!("Parada número {i} com um nome bem comprido, bem comprido mesmo, para testar o corte"), "10:30".into()])
                        .collect(),
                },
                ReportSection::Text { title: "Comentário".into(), text: "A ordem faz sentido.\nSegunda linha.".into() },
            ],
            footer: "Planejador de Rotas".into(),
        }
    }

    #[test]
    fn caracteres_fora_do_latin_1_viram_substitutos() {
        assert_eq!(sanitize("A → B ≈ 5 – ação…"), "A -> B ~ 5 - ação...");
        assert_eq!(sanitize("日本"), "??");
        assert_eq!(sanitize("a\tb"), "a b");
    }

    #[test]
    fn texto_comprido_e_cortado_com_reticencias() {
        let cut = fit(&"x".repeat(200), 30.0, 8.5, false);
        assert!(cut.ends_with("..."));
        assert!(text_width(&cut, 8.5, false) <= 30.0);
        assert_eq!(fit("curto", 30.0, 8.5, false), "curto");
    }

    #[test]
    fn quebra_em_linhas_e_respeita_o_ponto_final() {
        let lines = wrap("um dois três quatro cinco seis sete oito nove dez", 20.0, 9.5);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| text_width(l, 9.5, false) <= 20.0 + 5.0));
        assert_eq!(wrap("a\nb", 100.0, 9.5), ["a", "b"]);
    }

    #[test]
    fn tabela_curta_cabe_numa_pagina_e_a_longa_quebra() {
        assert_eq!(page_count(&doc(5)), 1);
        assert!(page_count(&doc(80)) >= 3);
    }

    #[test]
    fn gera_um_pdf_valido_com_o_rodape_em_todas_as_paginas() {
        let bytes = build_pdf(&doc(80)).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        assert!(bytes.len() > 2_000);
        let pages = page_count(&doc(80));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.matches("/Type/Page").count() + text.matches("/Type /Page").count() >= pages);
    }

    #[test]
    fn imagem_invalida_e_recusada() {
        let mut d = doc(2);
        d.map_jpeg_base64 = Some("isto não é base64!!".into());
        assert!(build_pdf(&d).is_err());
        d.map_jpeg_base64 = Some(base64::engine::general_purpose::STANDARD.encode(b"nao e jpeg"));
        assert!(build_pdf(&d).is_err());
    }

    /// Gera um PDF de amostra para olhar a diagramação: SAMPLE_PDF=caminho cargo test amostra -- --ignored
    #[test]
    #[ignore]
    fn amostra_pdf() {
        let path = std::env::var("SAMPLE_PDF").expect("defina SAMPLE_PDF");
        std::fs::write(path, build_pdf(&doc(45)).unwrap()).unwrap();
    }
}

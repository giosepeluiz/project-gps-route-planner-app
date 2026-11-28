//! Imagens dos mapas salvos: a captura do mapa (JPEG, vinda da tela) vira JPEG XL do tamanho que
//! cabe no relatório, para ocupar pouco espaço no disco; e volta a JPEG quando o relatório é
//! gerado depois, sem consultar nada.
//!
//! O codificador de JPEG XL usado é o `zune-jpegxl` (Rust puro, licença MIT/Apache/Zlib), que só
//! faz compressão **sem perdas**. Para a imagem ficar pequena, antes de codificar ela é reduzida
//! à largura do relatório e as cores ficam em 32 níveis (imperceptível num mapa e muito mais compressível). A leitura usa o `jxl-oxide` (Rust puro). Codificadores de JPEG XL
//! com perdas existem, mas têm licença AGPL/GPL (`jxl-encoder`, `jpegxl-rs`) ou exigem compilar
//! o libjxl em C++ (CMake), o que não combina com a licença MIT do app.

use std::io::Cursor;

use jpeg_encoder::{ColorType, Encoder};
use jxl_oxide::JxlImage;
use zune_core::bit_depth::BitDepth;
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::EncoderOptions;
use zune_jpeg::JpegDecoder;
use zune_jpegxl::JxlSimpleEncoder;

/// Largura máxima da imagem guardada (px): o mapa do relatório ocupa uns 17 cm, então 1100 px dá ~165 dpi.
pub const MAX_WIDTH: u32 = 1100;
/// Imagem maior que isto (em pixels) é recusada, para não estourar a memória.
const MAX_PIXELS: u64 = 40_000_000;
/// Qualidade do JPEG que volta para o relatório.
pub const REPORT_JPEG_QUALITY: u8 = 88;

/// Imagem RGB de 8 bits, linha por linha.
struct Rgb {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

fn decode_jpeg(jpeg: &[u8]) -> Result<Rgb, String> {
    let mut decoder = JpegDecoder::new(ZCursor::new(jpeg));
    decoder
        .decode_headers()
        .map_err(|_| "JPEG inválido.".to_owned())?;
    let info = decoder.info().ok_or("JPEG inválido.")?;
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("Imagem grande demais ou vazia.".into());
    }
    let data = decoder
        .decode()
        .map_err(|_| "Não foi possível ler o JPEG.".to_owned())?;
    if data.len() != (width * height * 3) as usize {
        return Err("O JPEG não veio em RGB.".into());
    }
    Ok(Rgb { width, height, data })
}

/// Reduz para `target_width` (mantendo a proporção) tirando a média dos pixels cobertos.
fn downscale(image: Rgb, target_width: u32) -> Rgb {
    if image.width <= target_width {
        return image;
    }
    let target_height =
        ((u64::from(image.height) * u64::from(target_width)) / u64::from(image.width)).max(2) as u32;
    let mut out = vec![0u8; (target_width * target_height * 3) as usize];
    for ty in 0..target_height {
        let y0 = (u64::from(ty) * u64::from(image.height) / u64::from(target_height)) as u32;
        let y1 = (((u64::from(ty) + 1) * u64::from(image.height)).div_ceil(u64::from(target_height)) as u32)
            .clamp(y0 + 1, image.height);
        for tx in 0..target_width {
            let x0 = (u64::from(tx) * u64::from(image.width) / u64::from(target_width)) as u32;
            let x1 = (((u64::from(tx) + 1) * u64::from(image.width)).div_ceil(u64::from(target_width))
                as u32)
                .clamp(x0 + 1, image.width);
            let mut sum = [0u32; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * image.width + x) * 3) as usize;
                    sum[0] += u32::from(image.data[i]);
                    sum[1] += u32::from(image.data[i + 1]);
                    sum[2] += u32::from(image.data[i + 2]);
                }
            }
            let count = (y1 - y0) * (x1 - x0);
            let o = ((ty * target_width + tx) * 3) as usize;
            for c in 0..3 {
                out[o + c] = ((sum[c] + count / 2) / count) as u8;
            }
        }
    }
    Rgb {
        width: target_width,
        height: target_height,
        data: out,
    }
}

/// Reduz cada cor a 32 níveis (5 bits), espalhando-os de 0 a 255 (o branco continua branco): o olho
/// não vê a diferença num mapa, e o codificador sem perdas comprime muito mais.
fn posterize(data: &mut [u8]) {
    for v in data {
        let level = (u32::from(*v) * 31 + 127) / 255;
        *v = ((level << 3) | (level >> 2)) as u8;
    }
}

/// JPEG (da captura do mapa) → JPEG XL pequeno, na largura do relatório.
pub fn jpeg_to_jxl(jpeg: &[u8], max_width: u32) -> Result<Vec<u8>, String> {
    let mut image = downscale(decode_jpeg(jpeg)?, max_width.clamp(64, 4096));
    posterize(&mut image.data);
    let options = EncoderOptions::new(
        image.width as usize,
        image.height as usize,
        ColorSpace::RGB,
        BitDepth::Eight,
    )
    .set_effort(7);
    let encoder = JxlSimpleEncoder::new(&image.data, options);
    let mut out = Vec::new();
    encoder
        .encode(&mut out)
        .map_err(|_| "Não foi possível gerar o JPEG XL.".to_owned())?;
    Ok(out)
}

/// JPEG XL guardado → JPEG para o relatório (PDF).
pub fn jxl_to_jpeg(jxl: &[u8], quality: u8) -> Result<Vec<u8>, String> {
    let image = JxlImage::builder()
        .read(Cursor::new(jxl))
        .map_err(|_| "JPEG XL inválido.".to_owned())?;
    let (width, height) = (image.width(), image.height());
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err("Imagem grande demais ou vazia.".into());
    }
    let render = image
        .render_frame(0)
        .map_err(|_| "Não foi possível ler o JPEG XL.".to_owned())?;
    let mut stream = render.stream_no_alpha();
    let channels = stream.channels() as usize;
    let mut raw = vec![0u8; (width as usize) * (height as usize) * channels];
    stream.write_to_buffer::<u8>(&mut raw);
    // Cinza vira RGB; RGB segue como está.
    let rgb: Vec<u8> = match channels {
        3 => raw,
        1 => raw.iter().flat_map(|&g| [g, g, g]).collect(),
        _ => return Err("Formato de imagem não suportado.".into()),
    };
    let mut out = Vec::new();
    Encoder::new(&mut out, quality.clamp(30, 100))
        .encode(&rgb, width as u16, height as u16, ColorType::Rgb)
        .map_err(|_| "Não foi possível gerar o JPEG.".to_owned())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um "mapa" de mentira: fundo claro, ruas e quadras, com um pouco de ruído de borda.
    pub(super) fn fake_map(width: u32, height: u32) -> Vec<u8> {
        let mut rgb = vec![0u8; (width * height * 3) as usize];
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 3) as usize;
                let street = x % 90 < 6 || y % 70 < 5;
                let block = (x / 90 + y / 70) % 3;
                let px = if street {
                    [250, 213, 120]
                } else {
                    [[236, 232, 224], [221, 232, 214], [238, 226, 226]][block as usize]
                };
                rgb[i..i + 3].copy_from_slice(&px);
            }
        }
        let mut jpeg = Vec::new();
        Encoder::new(&mut jpeg, 85)
            .encode(&rgb, width as u16, height as u16, ColorType::Rgb)
            .unwrap();
        jpeg
    }

    fn mean_abs_diff(a: &[u8], b: &[u8]) -> f64 {
        a.iter()
            .zip(b)
            .map(|(x, y)| f64::from(x.abs_diff(*y)))
            .sum::<f64>()
            / a.len() as f64
    }

    #[test]
    fn ida_e_volta_mantem_a_imagem_e_reduz_o_tamanho() {
        let jpeg = fake_map(1600, 1200);
        let jxl = jpeg_to_jxl(&jpeg, MAX_WIDTH).unwrap();
        assert_eq!(&jxl[..2], &[0xff, 0x0a], "assinatura do JPEG XL");
        let back = jxl_to_jpeg(&jxl, REPORT_JPEG_QUALITY).unwrap();
        let a = decode_jpeg(&jpeg).unwrap();
        let b = decode_jpeg(&back).unwrap();
        // Reduzida à largura do relatório, com a mesma proporção.
        assert_eq!(b.width, MAX_WIDTH);
        assert_eq!(b.height, 825);
        // Mesma imagem (comparada na mesma escala): diferença média pequena.
        let a_small = downscale(a, MAX_WIDTH);
        assert!(mean_abs_diff(&a_small.data, &b.data) < 4.0);
        eprintln!(
            "jpeg {} bytes → jxl {} bytes → jpeg {} bytes",
            jpeg.len(),
            jxl.len(),
            back.len()
        );
    }

    #[test]
    fn imagem_pequena_nao_e_ampliada() {
        let jpeg = fake_map(400, 300);
        let jxl = jpeg_to_jxl(&jpeg, MAX_WIDTH).unwrap();
        let back = decode_jpeg(&jxl_to_jpeg(&jxl, 80).unwrap()).unwrap();
        assert_eq!((back.width, back.height), (400, 300));
    }

    #[test]
    fn recusa_entrada_invalida() {
        assert!(jpeg_to_jxl(b"nao e jpeg", MAX_WIDTH).is_err());
        assert!(jpeg_to_jxl(&[], MAX_WIDTH).is_err());
        assert!(jxl_to_jpeg(b"nao e jxl", 80).is_err());
        assert!(jxl_to_jpeg(&[], 80).is_err());
    }

    #[test]
    fn posteriza_mantendo_preto_e_branco() {
        let mut v = [0u8, 1, 2, 3, 128, 253, 254, 255];
        posterize(&mut v);
        assert_eq!(v, [0, 0, 0, 0, 132, 255, 255, 255]);
    }
}

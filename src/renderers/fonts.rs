//! Font data is decompressed once; outlines are read on demand.
//! Parsing all 31,000 glyph outlines eagerly would exceed the WASM memory budget.
use crate::document::TextStyle;
use std::{
    io::{Cursor, Read},
    sync::OnceLock,
};
use ttf_parser::{Face, GlyphId};

static REGULAR: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
static BOLD: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();

pub fn bytes(bold: bool) -> Result<&'static [u8], String> {
    let (cache, compressed, expected): (_, &[u8], _) = if bold {
        (
            &BOLD,
            include_bytes!("../../assets/NotoSansSC-Bold.ttf.br"),
            10_585_448,
        )
    } else {
        (
            &REGULAR,
            include_bytes!("../../assets/NotoSansSC-Regular.ttf.br"),
            10_595_892,
        )
    };
    cache
        .get_or_init(|| {
            let mut decoded = Vec::with_capacity(expected);
            brotli::Decompressor::new(Cursor::new(compressed), 64 * 1024)
                .take((expected + 1) as u64)
                .read_to_end(&mut decoded)
                .map_err(|e| format!("解压内置字体失败: {e}"))?;
            if decoded.len() != expected {
                return Err("内置字体长度校验失败".into());
            }
            Ok(decoded)
        })
        .as_ref()
        .map(Vec::as_slice)
        .map_err(Clone::clone)
}

pub struct Fonts {
    pub regular: Face<'static>,
    pub bold: Face<'static>,
}
impl Fonts {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            regular: Face::parse(bytes(false)?, 0)
                .map_err(|e| format!("常规字体载入失败: {e:?}"))?,
            bold: Face::parse(bytes(true)?, 0).map_err(|e| format!("粗体字体载入失败: {e:?}"))?,
        })
    }
    pub fn face(&self, bold: bool) -> &Face<'static> {
        if bold { &self.bold } else { &self.regular }
    }
    pub fn advance(&self, ch: char, size: f32, style: &TextStyle) -> f32 {
        if ch == '\t' {
            return self.advance(' ', size, style) * 4.0;
        }
        if style.code {
            return if ch.is_ascii() { size * 0.6 } else { size };
        }
        let face = self.face(style.bold);
        let id = face.glyph_index(ch).unwrap_or(GlyphId(0));
        face.glyph_hor_advance(id).unwrap_or(face.units_per_em()) as f32 * size
            / face.units_per_em() as f32
    }
    pub fn natural_advance(&self, ch: char, size: f32, bold: bool) -> f32 {
        let face = self.face(bold);
        let id = face.glyph_index(ch).unwrap_or(GlyphId(0));
        face.glyph_hor_advance(id).unwrap_or(face.units_per_em()) as f32 * size
            / face.units_per_em() as f32
    }
    pub fn width(&self, text: &str, size: f32, style: &TextStyle) -> f32 {
        text.chars().map(|ch| self.advance(ch, size, style)).sum()
    }
    pub fn baseline(&self, size: f32, line_height: f32) -> f32 {
        let em = self.regular.units_per_em() as f32;
        let ascent = self.regular.ascender() as f32 / em * size;
        let descent = self.regular.descender() as f32 / em * size;
        (line_height - (ascent - descent)) / 2.0 + ascent
    }
}

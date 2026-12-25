//! `salus-reader pdf|image text` or `salus-reader pdf|image page NUMBER WIDTH`.
//! The document comes through standard input. Text goes out as a JSON list of
//! pages, a picture as the number of pages in 4 bytes followed by a PNG.
//!
//! A document may be hostile. This program is expected to fail, hang or be taken
//! over, and the helper starts it where that does no harm.

#[cfg(all(windows, feature = "attack"))]
mod attack;

use image::{
    codecs::png::PngEncoder, DynamicImage, ExtendedColorType, ImageEncoder, ImageReader, Limits,
};
use pdfium_render::prelude::*;
use std::io::{Cursor, Read, Write};

const MOST_PAGES: usize = 3000;
const TALLEST: u32 = 6000;

enum Wrong {
    Damaged,
    Protected,
}

type Result<T> = std::result::Result<T, Wrong>;

impl From<PdfiumError> for Wrong {
    fn from(e: PdfiumError) -> Self {
        match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                Wrong::Protected
            }
            _ => Wrong::Damaged,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    #[cfg(all(windows, feature = "attack"))]
    if let ["attack", rest @ ..] = args.as_slice() {
        return attack::main(rest);
    }
    let number = |s: &str| s.parse::<u32>().unwrap_or_else(|_| std::process::exit(2));
    let mut bytes = Vec::new();
    if std::io::stdin().read_to_end(&mut bytes).is_err() {
        std::process::exit(2);
    }
    let answer = match args.as_slice() {
        ["pdf", "text"] => pdf_text(&bytes),
        ["pdf", "page", n, width] => pdf_page(&bytes, number(n), number(width)),
        // Reading words in pictures comes in a later version.
        ["image", "text"] => picture(&bytes).map(|_| b"[\"\"]".to_vec()),
        ["image", "page", _, width] => picture(&bytes).and_then(|p| {
            let width = number(width).min(p.width());
            answer(1, &p.thumbnail(width, TALLEST))
        }),
        _ => std::process::exit(2),
    };
    let code = match answer {
        Ok(answer) => match std::io::stdout().write_all(&answer) {
            Ok(()) => 0,
            Err(_) => 2,
        },
        Err(Wrong::Damaged) => 10,
        Err(Wrong::Protected) => 11,
    };
    // Skips the clean-up of a library that a document may have confused.
    let _ = std::io::stdout().flush();
    std::process::exit(code)
}

fn answer(pages: u32, picture: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = pages.to_le_bytes().to_vec();
    let rgb = picture.to_rgb8();
    PngEncoder::new(&mut out)
        .write_image(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|_| Wrong::Damaged)?;
    Ok(out)
}

fn picture(bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| Wrong::Damaged)?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(400 << 20);
    limits.max_image_width = Some(30_000);
    limits.max_image_height = Some(30_000);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| Wrong::Damaged)?;
    // Phones store photos sideways and say so in the file.
    let turn = image::ImageDecoder::orientation(&mut decoder).map_err(|_| Wrong::Damaged)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| Wrong::Damaged)?;
    picture.apply_orientation(turn);
    Ok(picture)
}

fn library() -> Result<Pdfium> {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|e| Some(e.parent()?.to_path_buf()));
    let name = Pdfium::pdfium_platform_library_name_at_path(&folder.ok_or(Wrong::Damaged)?);
    match Pdfium::bind_to_library(name) {
        Ok(library) => Ok(Pdfium::new(library)),
        // A broken installation, not a broken document.
        Err(_) => std::process::exit(3),
    }
}

fn pdf_text(bytes: &[u8]) -> Result<Vec<u8>> {
    let library = library()?;
    let document = library.load_pdf_from_byte_slice(bytes, None)?;
    let mut pages = Vec::new();
    for page in document.pages().iter().take(MOST_PAGES) {
        let text = page.text()?.all();
        let clean: String = text
            .replace("\r\n", "\n")
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
        pages.push(clean);
    }
    if pages.is_empty() {
        return Err(Wrong::Damaged);
    }
    serde_json::to_vec(&pages).map_err(|_| Wrong::Damaged)
}

fn pdf_page(bytes: &[u8], number: u32, width: u32) -> Result<Vec<u8>> {
    let library = library()?;
    let document = library.load_pdf_from_byte_slice(bytes, None)?;
    let page = document
        .pages()
        .get(number.try_into().map_err(|_| Wrong::Damaged)?)?;
    let config = PdfRenderConfig::new()
        .set_target_width(width as i32)
        .set_maximum_height(TALLEST as i32);
    let drawn = page.render_with_config(&config)?;
    let (w, h) = (drawn.width() as u32, drawn.height() as u32);
    let picture = image::RgbaImage::from_raw(w, h, drawn.as_rgba_bytes()).ok_or(Wrong::Damaged)?;
    answer(document.pages().len() as u32, &picture.into())
}

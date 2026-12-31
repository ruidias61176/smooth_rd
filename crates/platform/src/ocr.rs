//! Reads the words in a picture with what Windows brings along. Nothing leaves the computer. After Smooth 0.7.
use windows::core::*;
use windows::Graphics::Imaging::*;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::Win32::System::WinRT::{CreateRandomAccessStreamOverStream, BSOS_DEFAULT};
use windows::Win32::UI::Shell::SHCreateMemStream;

/// For one of the user's languages, or else for any that is installed. An error if there is none.
fn engine() -> Result<OcrEngine> {
    OcrEngine::TryCreateFromUserProfileLanguages().or_else(|e| {
        let installed = OcrEngine::AvailableRecognizerLanguages()?;
        installed.into_iter().find_map(|l| OcrEngine::TryCreateFromLanguage(&l).ok()).ok_or(e)
    })
}
/// Is there a language Windows can read?
pub fn ready() -> bool {
    engine().is_ok()
}
/// A line of text for each line in the picture; none if there are no words in it. Takes a while.
pub fn read(path: &str) -> Result<Vec<String>> {
    let bytes = std::fs::read(path)?;
    let stream: IRandomAccessStream = unsafe {
        let s = SHCreateMemStream(Some(&bytes)).ok_or(Error::from(E_OUTOFMEMORY))?;
        CreateRandomAccessStreamOverStream(&s, BSOS_DEFAULT)?
    };
    let picture = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (picture.PixelWidth()?, picture.PixelHeight()?);
    let (sw, sh) = scaled(w, h, OcrEngine::MaxImageDimension()?);
    let size = BitmapTransform::new()?;
    size.SetScaledWidth(sw)?;
    size.SetScaledHeight(sh)?;
    size.SetInterpolationMode(BitmapInterpolationMode::Cubic)?;
    let picture = picture
        .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &size, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?
        .join()?;
    let found = engine()?.RecognizeAsync(&picture)?.join()?;
    Ok(found.Lines()?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string()).collect())
}
/// The letters on a screen are small for it: twice the size is read with far fewer mistakes. `most`: more it does not take.
fn scaled(w: u32, h: u32, most: u32) -> (u32, u32) {
    let long = w.max(h).max(1);
    let k = if long <= 2600 { 2.0 } else { 1.0f64 }.min(most as f64 / long as f64);
    (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_is_written() {
        use windows::Win32::Graphics::Gdi::*;
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        if !ready() {
            return eprintln!("no language to read with");
        }
        let (w, h) = (420, 60);
        let path = std::env::temp_dir().join(format!("smooth-ocr-{}.png", std::process::id()));
        unsafe {
            let screen = GetDC(None);
            let (dc, bmp) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, w, h));
            let old = SelectObject(dc, bmp.into());
            let _ = PatBlt(dc, 0, 0, w, h, WHITENESS);
            let font = CreateFontW(-18, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
            SelectObject(dc, font.into());
            let _ = TextOutW(dc, 12, 16, &"Training report 2030".encode_utf16().collect::<Vec<_>>());
            SelectObject(dc, old);
            let mut p = crate::image::from_hbitmap(bmp).unwrap();
            p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
            crate::image::save_png(&path, &p).unwrap();
            let _ = (DeleteObject(bmp.into()), DeleteObject(font.into()), DeleteDC(dc), ReleaseDC(None, screen));
        }
        let text = read(&path.to_string_lossy()).unwrap().join(" ");
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("Training report 2030"), "{text}");
    }
    #[test]
    fn small_ones_grow_and_large_ones_fit() {
        assert_eq!(scaled(300, 100, 10000), (600, 200));
        assert_eq!(scaled(3840, 2160, 10000), (3840, 2160));
        assert_eq!(scaled(20000, 10, 10000), (10000, 5));
        assert_eq!(scaled(2000, 1, 2600), (2600, 1));
    }
}

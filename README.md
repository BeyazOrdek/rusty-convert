# Rusty Convert

Sürükle-bırak ve sağ tık destekli, ultra hızlı Rust toplu fotoğraf / video / ses dönüştürücü.

## Özellikler

- **Fotoğraf dönüştürme:** `PNG`, `JPG`, `WebP`, `BMP`, `ICO`, `TIFF`, `QOI` (`HEIC`, `HEIF`, `AVIF` giriş desteği `ffmpeg` ile)
  - Kalite ayarı (`JPG` / `WebP`)
  - Boyutlandırma (`Orijinal`, `%75`, `%50`, `%25`, `Max 1920px`, `Max 1280px`)
- **Video dönüştürme (`ffmpeg`):** `MP4 (H.264)`, `MP4 (Küçük / Discord)`, `WebM (VP9)`, `MKV`, `GIF`, `MP3 (Ses çıkar)`, `WAV (Ses çıkar)`
- **Ses dönüştürme (`ffmpeg`):** `MP3`, `WAV`, `M4A (AAC)`, `OGG`, `FLAC`
- **Paralel işlem:** Aynı anda birden fazla dosyayı arka planda dönüştürür; canlı boyut karşılaştırması ve toplam tasarruf gösterir.
- **Tek dosya & hafif:** `5.69 MB` release binary, konsol penceresi açılmaz.

## Derleme

```bash
cargo build --release
```

Çıktı: `target/release/rusty-convert.exe`

## Windows Sağ Tık Menüsü

Dosya Gezgini'nde herhangi bir dosyaya sağ tık → **"Rusty Convert ile Dönüştür"** eklemek için:

```powershell
powershell -ExecutionPolicy Bypass -File .\register-context-menu.ps1
```

Kaldırmak için `unregister-context-menu.ps1` çalıştırılabilir.

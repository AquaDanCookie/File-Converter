<p align="center">
  <img src="assets/fileconverter-128.png?v=2" width="112" alt="File Converter icon">
</p>

<h1 align="center">File Converter</h1>

<p align="center">
  A native Rust file converter for Linux and Windows with a GUI, a CLI, batch
  conversion, automatic quality matching, and strict output-size limits.
</p>

<p align="center">
  <img alt="Rust" src="https://emblem.xdan.cc/badge.svg?label=rust&amp;message=2021&amp;look=connected&amp;labelColor=%233D3D3D&amp;color=%23FDD017&amp;icon=rust">
  <img alt="Platform: Linux and Windows" src="https://emblem.xdan.cc/badge.svg?label=platform&amp;message=Linux%20%7C%20Windows&amp;look=connected&amp;labelColor=%233D3D3D&amp;color=%23FDD017&amp;icon=linux">
  <img alt="License" src="https://emblem.xdan.cc/badge.svg?label=license&amp;message=MIT&amp;look=connected&amp;labelColor=%233D3D3D&amp;color=%23FDD017&amp;icon=material-symbols:license">
</p>

<p align="center">
  <img src="screenshots/File-Converter.png?v=4" alt="File Converter main window">
</p>

<p align="center">
  <img src="screenshots/Video-Settings.png" alt="Video size, frame rate and audio settings for a video">
</p>

---

## Features

- **Audio, video, image, and document conversion** in one app.
- **Native desktop GUI** built with `eframe`/`egui`, including drag and drop,
  file list, media information, progress, cancellation, and keyboard
  shortcuts (Ctrl+O to add files, Ctrl+Enter to convert, Delete to remove).
- **Command-line interface** for scripts and headless conversions.
- **Batch processing** with configurable parallelism.
- **Output folder control** for choosing a destination for every conversion,
  plus a one-time "Convert to folder..." action.
- **Automatic quality matching**:
  - Audio bitrate is matched to each source file.
  - WAV/PCM files work even when `ffprobe` omits the stream bitrate.
  - Video CRF and image quality can also follow the source.
- **Video settings**: change the size, frame rate, audio quality and audio
  sample rate of a video.
- **Strict maximum file size**:
  - The final output is checked after encoding.
  - Bitrate, sample rate, image quality, or image scale are reduced as needed.
  - If the target cannot be reached, the conversion fails instead of leaving an
    oversized file.
- **Presets and defaults** in one JSON file you can edit.
- **KDE/Dolphin integration** with a “Convert with File Converter…” context
  menu entry. On Windows, the installer adds it to **Send to**.
- **Application icon** integrated into the window, taskbar, and app menu.
- Metadata, chapters, and cover art are preserved where the target format
  supports them.

## Supported formats

| Category | Output formats |
| --- | --- |
| Audio | FLAC, AAC, OGG, MP3, WAV, M4A, OPUS |
| Video | WEBM, MKV, MP4, OGV, AVI, GIF |
| Image | PNG, JPG, ICO, WEBP, AVIF |
| Document | PDF |

Video files can also be converted to audio-only formats. Images and documents
can be converted to PDF, and documents can be converted to image formats.

Common inputs include:

- **Audio:** MP3, FLAC, WAV, M4A, OGG, OPUS, AAC, AIFF, WMA, and more.
- **Video:** MP4, MKV, WebM, MOV, AVI, WMV, FLV, MPEG, TS, VOB, GIF, and more.
- **Images:** PNG, JPEG, WebP, AVIF, TIFF, BMP, ICO, SVG, HEIC, PSD, and
  several RAW formats.
- **Documents:** PDF, DOC/DOCX, ODT, XLS/XLSX, ODS, PPT/PPTX, and ODP.

Run `fileconverter --list-formats` to print the current conversion matrix.

## Requirements

### Runtime tools

| Tool | Used for | Package examples |
| --- | --- | --- |
| `ffmpeg` / `ffprobe` | Audio and video conversion | `ffmpeg` |
| ImageMagick 7 (`magick`) | Image conversion and PDF fallback | `imagemagick` |
| LibreOffice (`soffice`) | Office document conversion | `libreoffice` |
| `img2pdf` | Optional image-to-PDF assembly | `img2pdf` |
| Ghostscript (`gs`) | PDF compression and PDF size limits | `ghostscript` |

On Arch Linux:

```bash
sudo pacman -S --needed ffmpeg imagemagick libreoffice img2pdf ghostscript
```

On Windows 10 and 11, install the ones you need with `winget`:

```powershell
winget install Gyan.FFmpeg
winget install ImageMagick.ImageMagick
winget install TheDocumentFoundation.LibreOffice
winget install ArtifexSoftware.GhostScript
```

### Build requirements

- Current stable Rust toolchain with Cargo.
- On Linux, the desktop development libraries required by `eframe`/`winit`, and
  `pkg-config`.
- On Windows, the Visual Studio C++ build tools.

Install Rust with [rustup](https://rustup.rs/) if needed.

## Installation

Downloads for both systems are on the
[Releases](https://github.com/AquaDanCookie/File-Converter/releases/latest)
page.

### Linux

```bash
tar xzf File-Converter-*-x86_64-linux.tar.gz
cd File-Converter-*-x86_64-linux
./install.sh
```

The download needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36, or
later). You can also run `./install.sh` in a clone of this repository, which
builds the program first.

The installer:

1. Builds the Rust release binary, if you are not using the download.
2. Installs it as `~/.local/bin/fileconverter`.
3. Installs the application entry and icon theme files.
4. Installs the Dolphin service menu.
5. Creates presets in `~/.config/file-converter/presets.json` if needed.
6. Refreshes KDE and desktop caches.

Make sure `~/.local/bin` is on your `PATH`.

### Windows

1. Download `File-Converter-<version>-x86_64-windows.zip` and choose
   **Extract All**.
2. Run `File Converter.exe`, or run `install.cmd` to copy the app to
   `%LOCALAPPDATA%\Programs\File Converter` and add it to the Start menu and the
   **Send to** menu. It does not need administrator rights.

The programs are not code-signed, so SmartScreen may warn you the first time:
choose **More info**, then **Run anyway**. `install.cmd -Uninstall` removes the
app and keeps your presets.

### Build without installing

```bash
cargo build --release
./target/release/fileconverter
```

On Windows, `cargo build --release --features windows-gui` also builds
`fileconverter-gui.exe`, the version without a console window.

## Usage

### GUI

```bash
fileconverter
fileconverter song.wav
fileconverter *.mp4
```

Without `--to`, the GUI opens with the supplied files. You can also launch
**File Converter** from the application menu or use the Dolphin context menu.
On Windows, use the Start menu, or right-click files and choose
**Send to > File Converter**.

### CLI

On Windows, use `fileconverter.exe` from the folder you unpacked or installed.

```bash
# Video to WebM
fileconverter clip.mp4 --to webm

# Audio to MP3, using automatic source-matched quality
fileconverter song.wav --to mp3

# Smaller video: 720 pixels high, 30 fps, 128 kbps audio
fileconverter clip.mp4 --to mp4 --height 720 --fps 30 --bitrate 128

# Image conversion with explicit options
fileconverter photo.png --to jpg --scale 80 --quality 85

# Convert a video to an audio file
fileconverter recording.mkv --to mp3

# Office document to PDF
fileconverter report.docx --to pdf

# Fit the output under 20 MB
fileconverter movie.mp4 --to mp4 --max-size 20

# Put outputs in a different directory
fileconverter *.wav --to flac --outdir ~/Music/converted
```

### CLI options

| Option | Description |
| --- | --- |
| `--to <FORMAT>` | Target format. Without it, the GUI opens. |
| `--max-size <MB>` | Hard output limit in decimal megabytes. |
| `--bitrate <K>` | Audio bitrate in kbps, also for the sound of a video. Defaults to auto. |
| `--sample-rate <HZ>` | Resample audio, for example `48000`. |
| `--width <PX>` | Video width, 1 to 7680. |
| `--height <PX>` | Video height, 1 to 4320. |
| `--fps <N>` | Video frame rate, 1 to 120. Defaults to the source. |
| `--crf <N>` | Video CRF from 0 to 51. Lower is better. Defaults to auto. |
| `--preset <NAME>` | Video encoder preset, from `ultrafast` to `veryslow`. |
| `--vbitrate <K>` | Video bitrate in kbps. Overrides CRF. |
| `--scale <PCT>` | Image scale percentage. |
| `--quality <Q>` | Image quality from 1 to 100. Defaults to auto. |
| `--outdir <DIR>` | Output directory. Defaults to the source directory. |
| `--jobs <N>` | Number of parallel conversions. Defaults to 2. |
| `--gui` | Force the GUI even when `--to` is supplied. |
| `--list-formats` | Print supported conversions and exit. |

Use `fileconverter --help` for the complete list.

## Video settings

These work for MP4, MKV, WebM, OGV, AVI and GIF output. Anything you leave empty
stays as it is in the source.

- **Size:** with only a width or only a height, the other one follows the source
  shape. With both, the video gets exactly that size, and black bars fill the
  rest if the shape differs. Odd numbers are rounded up to even ones, except for
  GIF, because the video formats need that.
- **Frame rate:** 1 to 120 fps. `23.976`, `29.97` and `59.94` give the exact
  broadcast rates. GIFs use 15 fps unless you choose another, up to 50.
- **Audio quality and sample rate:** a format that does not support the chosen
  value uses the closest one it has. WebM sound, for example, is always 8, 12,
  16, 24 or 48 kHz and at most 256 kbps. GIF has no sound.

## Automatic quality

The default audio setting is **Match source**. For each file, the app:

1. Reads the source audio stream bitrate with `ffprobe`.
2. Derives the bitrate for PCM/WAV sources from
   `sample rate × channels × bit depth` when `ffprobe` does not provide one.
3. Picks the closest quality the selected output format supports.

Examples:

| Source | Detected bitrate | Auto output |
| --- | --- | --- |
| 16-bit / 44.1 kHz stereo WAV | 1411 kbps | MP3 320 kbps |
| 24-bit / 48 kHz stereo WAV | 2304 kbps | MP3 320 kbps |
| 8-bit / 8 kHz mono WAV | 64 kbps | MP3 128 kbps |

Video and image quality can also use source-based automatic values. Because
quality is resolved per job, a batch can contain files with different source
bitrates.

## Maximum file size

`--max-size` and the GUI's **Max file size** field use decimal megabytes
(`GB`, `MiB` and `GiB` are also accepted):
`20` means 20,000,000 bytes.

The limit is enforced after encoding. If the first attempt is too large, the
app retries with a smaller bitrate, lower sample rate, lower image quality, or a
smaller image scale. If the output still cannot fit, the conversion fails and
the oversized output is removed.

Notes:

- Audio: lossy formats can be reduced automatically. Lossless **FLAC/WAV**
  output is accepted when it already fits; if it is over the limit, the app
  reports an error because lossless output cannot be shrunk by lowering a
  bitrate.
- Video: the total budget is split between video and audio (a chosen audio
  quality is lowered if it would take more than half), and the result is
  encoded in two passes so the available bits are spread evenly across the
  whole clip. Frame dropping is disabled, so the output does not develop
  stutters or cut-outs. MP4, MKV, WebM, OGV, and AVI work with the
  size-fitting logic.
- Images: quality and scale are reduced as needed.
- PDF: Ghostscript is required to shrink PDFs. If it cannot reach the requested
  size, the conversion fails instead of leaving an oversized PDF.
- Extremely small targets for formats with codec minimums, such as some AVI or
  GIF outputs, may fail. The app never reports an oversized result as a
  successful conversion.

## Dolphin integration

After running `./install.sh`, select one or more files in Dolphin, right-click,
and choose:

```text
Convert with File Converter…
```

If the entry does not appear, restart Dolphin. The service menu uses the
installed `~/.local/bin/fileconverter` binary.

## Presets

Presets and category defaults live in:

```text
~/.config/file-converter/presets.json        Linux
%APPDATA%\file-converter\presets.json        Windows
```

The file contains defaults for audio, video, image, and document conversions,
plus user presets. `null` means automatic source matching. Edit the file and
press **Reload** in the GUI to apply changes.

For example, a preset for small 720p videos:

```json
{
  "name": "MP4 720p 30 fps",
  "category": "video",
  "format": "mp4",
  "options": { "height": 720, "fps": 30, "bitrate": 128, "sample_rate": 44100 }
}
```

To regenerate the default file:

```bash
fileconverter --write-default-presets
```

## Project layout

```text
src/
  main.rs       Application entry point
  gui_main.rs   Windows entry point without a console window
  cli.rs        Command-line interface and headless conversion
  gui.rs        egui/eframe desktop interface
  theme.rs      GUI fonts, colors and spacing for light and dark mode
  engine.rs     Conversion engine, quality matching, size enforcement
  matrix.rs     Input detection and conversion matrix
  presets.rs    Preset loading, migration, and saving
  probe.rs      ffprobe-based media inspection
  system.rs     Differences between Linux and Windows
assets/         Application icons
windows/        Installer for Windows
fileconverter-app.desktop   Application menu entry
fileconverter.desktop       Dolphin service menu
install.sh      Build and install into the user account
uninstall.sh    Remove the installed application
```

The application itself is implemented entirely in Rust. The install scripts are
packaging helpers.

## Development

```bash
cargo fmt --check
cargo check
cargo test
cargo build --release
```

Install the current build locally:

```bash
./install.sh
```

Remove it:

```bash
./uninstall.sh
```

`uninstall.sh` keeps `~/.config/file-converter` so presets are not lost.

## Notes

- The app is developed on Linux and integrates with KDE Plasma/Dolphin.
  The GUI itself runs on Wayland and X11. It has been tested on Arch Linux
  with KDE Plasma 6 on Wayland.
- Every Windows build is started on GitHub's Windows runner, where it converts
  audio, video, image, PDF and Word files and opens its window. It has not been
  tested on a home PC yet.
- The Windows version needs a graphics driver with OpenGL 2 or newer. Some
  virtual machines and remote desktops do not have one; the command line still
  works there.
- `img2pdf` is optional; ImageMagick is used as a fallback when it is absent.
- Ghostscript is optional for general PDF conversion but required for PDF size
  limits.
- Office document conversion depends on LibreOffice.
- If a conversion cannot satisfy a requested size limit, it exits with an error
  rather than writing an oversized file.

## License

MIT

# Changelog

## [2.3.0] (2027-01-02)

### Added

- Video size: set a width, a height or both. One of them keeps the aspect
  ratio; both give that exact size, with black bars if the shape differs.
- Frame rate from 1 to 120 fps, including 23.976 and 29.97. GIFs go up to 50.
- Audio quality and sample rate for the sound of a video.
- The same settings on the command line: `--width`, `--height`, `--fps`,
  `--bitrate` and `--sample-rate`. They can also be saved in presets.

### Changed

- `--bitrate` now also sets the audio bitrate of videos. Before, it was ignored
  for them.
- The window is a little taller, and its options scroll when they do not fit.

### Fixed

- GIF to WEBM works again with current ffmpeg versions and keeps transparency.
- MP3, OGG and AVI no longer fail with an 88.2 or 96 kHz sample rate. They use
  48 kHz, the highest these formats take here.
- Mono recordings convert to OGG instead of failing at high bitrates.

## [2.2.0] (2026-12-28)

### Added

- Windows 10 and 11 version, with the same app window and command line as on
  Linux. The zip has `File Converter.exe` for the window and
  `fileconverter.exe` for the terminal.
- `install.cmd` on Windows adds File Converter to the Start menu and to the
  **Send to** menu, so you can right-click files and convert them.
- Wildcards such as `fileconverter *.wav --to mp3` work in the Windows
  Command Prompt and PowerShell too.

### Changed

- `install.sh` uses the program from the Linux download when it is there, so
  installing no longer needs Rust. In a source checkout it still builds first.
- The Linux download now has the installer, menu entries and icons in one
  folder. Before, it had only the program, README and licence.
- The Linux download needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12).
  Earlier downloads needed the newer glibc of Ubuntu 24.04.

### Fixed

- PNG to PDF no longer makes a page many metres wide for images that store no
  real resolution, such as frames saved from a video. Converting that PDF again
  could take minutes and fail.
- `--outdir` creates the folder if it does not exist yet. Before, every
  conversion into a new folder failed.

## [2.1.0] (2026-12-04)

### Added

- Light and dark theme based on the app icon, using the system font.
- Keyboard control in the file list: Up/Down, Delete, Ctrl+O and Ctrl+Enter.
- A summary after each run, with Show report and Open folder.
- The size field accepts GB, MiB and GiB.

### Changed

- Media info opens in the background instead of freezing the window.
- The command line returns an error code when any file fails, not only when all
  of them do.
- An invalid maximum file size blocks the conversion. Before, it was ignored.

### Fixed

- Parallel jobs with the same output name no longer overwrite each other.
- Cancel and timeouts also stop LibreOffice.
- PDF to PDF keeps every page.
- Icons, multi-page TIFFs and animated GIFs convert their largest frame instead
  of leaving stray files.
- PNGs larger than 256 px can be saved as ICO.
- Higher quality settings for OGV no longer give lower quality.
- Failed conversions no longer leave partial files behind.

## [2.0.3] (2026-11-27)

### Changed

- Videos with a size limit are encoded in two passes, which spreads the
  available bits over the whole clip. This also covers OGV and AVI.

### Fixed

- Size-limited videos no longer stutter from dropped frames.

## [2.0.2] (2026-11-11)

### Added

- Choose an output folder for every conversion, or once with
  **Convert to folder...**

## [2.0.1] (2026-11-09)

### Changed

- New app icon.

## [2.0.0] (2026-11-04)

### Added

- First release of the Rust version: audio, video, image and document
  conversion with a window, a command line, batches, automatic quality and a
  maximum output size.

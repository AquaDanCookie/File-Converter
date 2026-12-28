# Installs File Converter for the current user. No administrator rights needed.
#   install.cmd              install or update
#   install.cmd -Uninstall   remove it, keeping your presets
param([switch]$Uninstall)

$ErrorActionPreference = 'Stop'
$target = Join-Path $env:LOCALAPPDATA 'Programs\File Converter'
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) 'File Converter.lnk'
$sendTo = Join-Path ([Environment]::GetFolderPath('SendTo')) 'File Converter.lnk'
$files = 'File Converter.exe', 'fileconverter.exe', 'install.ps1', 'install.cmd',
    'README.md', 'LICENSE', 'CHANGELOG.md'

if ($Uninstall) {
    foreach ($path in $startMenu, $sendTo) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    foreach ($name in $files) {
        $path = Join-Path $target $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    if ((Test-Path -LiteralPath $target) -and -not (Get-ChildItem -LiteralPath $target -Force)) {
        Remove-Item -LiteralPath $target
    }
    Write-Host 'File Converter was removed. Your presets are still in'
    Write-Host "  $(Join-Path $env:APPDATA 'file-converter')"
    return
}

New-Item -ItemType Directory -Force -Path $target | Out-Null
foreach ($name in $files) {
    $source = Join-Path $PSScriptRoot $name
    if ($source -ne (Join-Path $target $name)) {
        Copy-Item -LiteralPath $source -Destination $target -Force
    }
}
# Windows blocks downloaded programs until this mark is gone.
Get-ChildItem -LiteralPath $target -File | Unblock-File

$shell = New-Object -ComObject WScript.Shell
foreach ($path in $startMenu, $sendTo) {
    $shortcut = $shell.CreateShortcut($path)
    $shortcut.TargetPath = Join-Path $target 'File Converter.exe'
    $shortcut.WorkingDirectory = $env:USERPROFILE
    $shortcut.Description = 'Convert and compress audio, video, image and document files'
    $shortcut.Save()
}

Write-Host "Installed in $target"
Write-Host 'Start it from the Start menu, or right-click files and choose Send to > File Converter.'
Write-Host "Command line: $(Join-Path $target 'fileconverter.exe')"

$missing = @()
if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) { $missing += 'Gyan.FFmpeg' }
if (-not (Get-Command magick -ErrorAction SilentlyContinue) -and
    -not (Test-Path "$env:ProgramFiles\ImageMagick-*\magick.exe")) { $missing += 'ImageMagick.ImageMagick' }
if (-not (Test-Path "$env:ProgramFiles\LibreOffice\program\soffice.com")) { $missing += 'TheDocumentFoundation.LibreOffice' }
if ($missing) {
    Write-Host ''
    Write-Host 'These tools do the conversions and were not found. Install the ones you need:'
    foreach ($id in $missing) { Write-Host "  winget install $id" }
}

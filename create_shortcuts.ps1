$ErrorActionPreference = 'Stop'
$baseDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$exePath = Join-Path $baseDir "FastDL Studio.exe"
$icoPath = Join-Path $baseDir "assets\fastdl_black_v31.ico"

if (-not (Test-Path $exePath)) {
    throw "FastDL Studio.exe not found at $exePath"
}

$desktopDir = [Environment]::GetFolderPath('Desktop')
$startMenuPrograms = Join-Path ([Environment]::GetFolderPath('StartMenu')) "Programs"

$targets = @(
    (Join-Path $desktopDir "FastDL Studio.lnk"),
    (Join-Path $startMenuPrograms "FastDL Studio.lnk")
)

$wshell = New-Object -ComObject WScript.Shell
foreach ($lnkPath in $targets) {
    $sc = $wshell.CreateShortcut($lnkPath)
    $sc.TargetPath = $exePath
    $sc.WorkingDirectory = $baseDir
    if (Test-Path $icoPath) {
        $sc.IconLocation = "$icoPath,0"
    }
    $sc.WindowStyle = 1
    $sc.Description = "FastDL Studio v3.1.1 - Rust Indirme ve WARP Yoneticisi"
    $sc.Save()
    Write-Output "Created shortcut: $lnkPath"
}

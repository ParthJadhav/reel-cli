$ErrorActionPreference = "Stop"

$BinName = "reel-cli"
$Repo = if ([string]::IsNullOrWhiteSpace($env:REEL_CLI_REPO)) { "ParthJadhav/reel-cli" } else { $env:REEL_CLI_REPO }
$InstallDir = if ([string]::IsNullOrWhiteSpace($env:REEL_CLI_INSTALL_DIR)) {
    Join-Path $env:LOCALAPPDATA "Programs\reel-cli\bin"
} else {
    $env:REEL_CLI_INSTALL_DIR
}
$Version = if ([string]::IsNullOrWhiteSpace($env:REEL_CLI_VERSION)) { "latest" } else { $env:REEL_CLI_VERSION }

function Say {
    param([string]$Message)
    Write-Host $Message
}

function Fail {
    param([string]$Message)
    Write-Error $Message
    exit 1
}

function HasCommand {
    param([string]$Name)
    return [bool](Get-Command $Name -ErrorAction SilentlyContinue)
}

function Refresh-Path {
    $machinePath = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $env:Path = @($machinePath, $userPath, $InstallDir) -join ";"
}

function Ensure-InstallDir {
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
}

function Ensure-UserPath {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if (-not [string]::IsNullOrWhiteSpace($userPath)) {
        $parts = $userPath -split ";"
    }

    if ($parts -notcontains $InstallDir) {
        $newPath = (@($parts) + $InstallDir | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }) -join ";"
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Say "Added $InstallDir to your user PATH."
    }

    Refresh-Path
}

function Download {
    param(
        [string]$Url,
        [string]$OutFile
    )
    Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing
}

function Install-Ffmpeg {
    Refresh-Path
    if ((HasCommand "ffmpeg") -and (HasCommand "ffprobe")) {
        return
    }

    Say "Installing FFmpeg..."
    if (HasCommand "winget") {
        winget install --id Gyan.FFmpeg -e --source winget --accept-source-agreements --accept-package-agreements
    } elseif (HasCommand "choco") {
        choco install ffmpeg -y
    } elseif (HasCommand "scoop") {
        scoop install ffmpeg
    } else {
        Fail "Install winget, Chocolatey, or Scoop so the installer can install FFmpeg."
    }

    Refresh-Path
    if (-not ((HasCommand "ffmpeg") -and (HasCommand "ffprobe"))) {
        Fail "FFmpeg installed, but ffmpeg/ffprobe are not on PATH yet. Open a new PowerShell window and run this installer again."
    }
}

function Install-YtDlp {
    Refresh-Path
    if (HasCommand "yt-dlp") {
        return
    }

    Say "Installing yt-dlp..."
    $ytDlpPath = Join-Path $InstallDir "yt-dlp.exe"
    Download "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" $ytDlpPath
}

function Release-BaseUrl {
    if ($Version -eq "latest") {
        return "https://github.com/$Repo/releases/latest/download"
    }
    return "https://github.com/$Repo/releases/download/$Version"
}

function Install-ReelCli {
    if ([Environment]::Is64BitOperatingSystem -eq $false) {
        Fail "reel-cli currently ships a 64-bit Windows build only."
    }

    $target = "x86_64-pc-windows-msvc"
    $archiveName = "$BinName-$target.zip"
    $archiveUrl = "$(Release-BaseUrl)/$archiveName"
    $tmpDir = Join-Path ([IO.Path]::GetTempPath()) "reel-cli-install-$([guid]::NewGuid())"
    $zipPath = Join-Path $tmpDir $archiveName

    New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
    Say "Installing $BinName from $archiveUrl..."
    Download $archiveUrl $zipPath
    Expand-Archive -Path $zipPath -DestinationPath $tmpDir -Force

    $exe = Get-ChildItem -Path $tmpDir -Recurse -Filter "$BinName.exe" | Select-Object -First 1
    if ($null -eq $exe) {
        Remove-Item -Recurse -Force $tmpDir
        Fail "release archive did not contain $BinName.exe"
    }

    Copy-Item $exe.FullName (Join-Path $InstallDir "$BinName.exe") -Force
    Remove-Item -Recurse -Force $tmpDir
}

Ensure-InstallDir
Ensure-UserPath
Install-Ffmpeg
Install-YtDlp
Install-ReelCli
Refresh-Path

$InstalledBin = Join-Path $InstallDir "$BinName.exe"
& $InstalledBin --doctor
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

Say "Installed $BinName to $InstalledBin."

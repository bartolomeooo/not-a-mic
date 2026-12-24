$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$downloads = "https://github.com/bartolomeooo/not-a-mic/releases/latest/download"
$archive = "not-a-mic-windows-x86_64.zip"
$folder = Join-Path $env:LOCALAPPDATA "Programs\Not a Mic"
$work = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
New-Item -ItemType Directory $work | Out-Null
try {
    Write-Host "Downloading Not a Mic"
    $file = Join-Path $work $archive
    $sums = Join-Path $work "SHA256SUMS"
    Invoke-WebRequest -UseBasicParsing "$downloads/$archive" -OutFile $file
    Invoke-WebRequest -UseBasicParsing "$downloads/SHA256SUMS" -OutFile $sums
    $line = Get-Content $sums | Where-Object { $_.EndsWith(" $archive") }
    if (-not $line -or (Get-FileHash $file -Algorithm SHA256).Hash -ne $line.Split(" ")[0]) {
        throw "The downloaded file is damaged."
    }
    if (Get-Process "not-a-mic" -ErrorAction SilentlyContinue) {
        throw "Close Not a Mic and run this again."
    }
    New-Item -ItemType Directory -Force $folder | Out-Null
    Expand-Archive $file $folder -Force
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Programs")) "Not a Mic.lnk"))
    $shortcut.TargetPath = Join-Path $folder "not-a-mic.exe"
    $shortcut.Save()
    Write-Host "Installed in $folder. You can start it from the Start menu."
} finally {
    Remove-Item -Recurse -Force $work
}

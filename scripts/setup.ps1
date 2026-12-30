# Installs NOCA on this laptop. Safe to run again: it skips what is already there.
# Needs Docker Desktop, Python 3.12+ and Google Chrome. A git clone also needs Rust (https://rustup.rs).
param([switch]$SkipApp)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
function Invoke-Checked([scriptblock]$Run) { & $Run; if ($LASTEXITCODE) { throw "Failed: $Run" } }

foreach ($name in 'providers', 'settings') {
    if (-not (Test-Path "$name.json")) { Copy-Item "$name.example.json" "$name.json"; Write-Host "Created $name.json" }
}

# NVIDIA's controllers, checked against the checksums of release v0.0.2
$files = @{
    'noca-controllers-linux-x86_64-v0.0.2.tar.gz' = '204505b8146c257c6af668e6745c6daedfdc78b0c67ae1598ff4380d5613f5da'
    'noca-controllers-windows-v0.0.2.zip'         = '73fd1a38102a38001b18d332de8462431d3c8d9b6a5e16d65efc35ea933c7843'
}
New-Item -ItemType Directory -Force downloads | Out-Null
foreach ($f in $files.GetEnumerator()) {
    $path = "downloads\$($f.Key)"
    if (-not (Test-Path $path)) {
        Write-Host "Downloading $($f.Key)"
        Invoke-Checked { curl.exe -fL -o $path "https://github.com/NVIDIA/NOCA/releases/download/v0.0.2/$($f.Key)" }
    }
    if ((Get-FileHash $path).Hash -ne $f.Value) { throw "Wrong checksum: $path. Delete the file and try again." }
}
[IO.File]::WriteAllText("$root\downloads\controller-checksums.txt", (($files.GetEnumerator() | ForEach-Object { "$($_.Value)  $($_.Key)" }) -join "`n") + "`n")
if (-not (Test-Path windows\controllers\computer_controller.exe)) { Expand-Archive downloads\noca-controllers-windows-v0.0.2.zip windows\controllers -Force }

Invoke-Checked { docker compose build desktop }

# Own certificate, access token and viewer password for each computer. Only you can read them.
foreach ($s in @(@('secrets', 'desktop'), @('windows\secrets', 'host.docker.internal'))) {
    New-Item -ItemType Directory -Force $s[0] | Out-Null
    Invoke-Checked { docker run --rm -u 0 --entrypoint sh -e "HOST_NAME=$($s[1])" -v "$root\$($s[0]):/secrets" -v "$root\scripts\make-secrets.sh:/make.sh:ro" nvidia-noca-desktop:v0.0.2 -c "tr -d '\r' < /make.sh | sh" }
    Invoke-Checked { icacls $s[0] /inheritance:r /grant:r "$env:USERDOMAIN\${env:USERNAME}:(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null }
}

Invoke-Checked { python -m pip install -q -r requirements.txt }
# The release zip already contains NOCA.exe; a git clone builds it.
if (-not $SkipApp -and ((Test-Path .git) -or -not (Test-Path NOCA.exe))) {
    Invoke-Checked { cargo build --release --manifest-path app\Cargo.toml --target-dir app\target }
    Copy-Item app\target\release\noca-desktop.exe NOCA.exe -Force
}
& "$PSScriptRoot\install-shortcuts.ps1"
Write-Host 'Done. Put your key into Windows (see README), then open NOCA from the Start menu.'

# Copies NOCA to your own Linux server and starts it there. Run again to update.
# Needs Docker on the server and SSH access with a key. Opens no port to the internet.
param([Parameter(Mandatory)][string]$SshHost, [string]$Folder = 'noca')
$ErrorActionPreference = 'Stop'
if ($Folder -notmatch '^[\w-]+$') { throw 'The folder may only have letters, numbers, - and _.' }
Set-Location (Split-Path $PSScriptRoot)
$pack = Join-Path $env:TEMP "noca-$(Get-Random).tar"
try {
    tar -cf $pack --exclude=__pycache__ agent agent.toml compose.yaml desktop speech scripts/make-secrets.sh downloads/noca-controllers-linux-x86_64-v0.0.2.tar.gz downloads/controller-checksums.txt -C server compose.server.yaml noca.sh
    if ($LASTEXITCODE) { throw 'Packing failed. Run scripts\setup.ps1 first.' }
    scp -q $pack "${SshHost}:noca-upload.tar"
    if ($LASTEXITCODE) { throw 'Upload failed.' }
} finally { Remove-Item $pack -ErrorAction SilentlyContinue }
$run = @"
set -e; mkdir -p ~/$Folder; chmod 700 ~/$Folder; cd ~/$Folder; tar xf ~/noca-upload.tar; rm ~/noca-upload.tar
find . -path ./secrets -prune -o -type f \( -name '*.sh' -o -name '*.py' -o -name '*.yaml' -o -name '*.toml' -o -name Dockerfile \) -exec sed -i 's/\r$//' {} +
chmod 755 noca.sh; mkdir -p secrets; export COMPOSE_FILE=compose.yaml:compose.server.yaml
nice docker compose --progress quiet build
docker run --rm -u 0 --entrypoint sh -v ./secrets:/secrets -v ./scripts/make-secrets.sh:/make.sh:ro nvidia-noca-desktop:v0.0.2 /make.sh
docker compose --progress quiet up -d; docker compose ps --format '{{.Name}} {{.Status}}'
"@ -replace "`r", ''
$run = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($run))
ssh $SshHost "echo $run | base64 -d | bash"
if ($LASTEXITCODE) { throw 'Starting on the server failed.' }
Write-Host "Done. Set `"ssh_host`": `"$SshHost`" and `"folder`": `"$Folder`" in settings.json."

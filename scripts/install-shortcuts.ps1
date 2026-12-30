# Puts NOCA on the desktop and in the Start menu, so Windows search finds it.
$root = Split-Path $PSScriptRoot
$shell = New-Object -ComObject WScript.Shell
foreach ($place in 'Desktop', 'Programs') {
    $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath($place)) 'NOCA.lnk'))
    $link.TargetPath = "$root\NOCA.exe"
    $link.WorkingDirectory = $root
    $link.Description = 'NVIDIA NOCA: an AI that uses its own small computer'
    $link.Save()
    Write-Host "Created $($link.FullName)"
}

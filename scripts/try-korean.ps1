# Installs and starts Forge as somebody with a Korean name on a Korean Windows.
#
#   scripts/try-korean.ps1 -Program target/debug/examples/play.exe -Out pictures
#
# A Windows that runs cannot change its code page. Java gets the Korean one from
# its manifest instead, and moru reads it in the registry.
# For disposable machines only.
param(
    [Parameter(Mandatory)] [string] $Program,
    [string] $Out = 'pictures'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Program = (Resolve-Path $Program).Path
$User = 'C:\Users\박철수'
$Root = "$User\moru"
$Work = Join-Path $env:RUNNER_TEMP 'java'
New-Item -ItemType Directory -Force $Root, "$User\AppData\Local\Temp", $Work | Out-Null
$env:USERPROFILE = $User
$env:TEMP = $env:TMP = "$User\AppData\Local\Temp"
Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage' ACP 949
[Console]::OutputEncoding = [Text.Encoding]::UTF8

@'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">ko-KR</activeCodePage>
    </windowsSettings>
  </application>
</assembly>
'@ | Set-Content "$Work\korean.manifest"
$Mt = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\mt.exe' | Sort-Object FullName | Select-Object -Last 1

function Invoke-Moru([string[]] $Words) {
    Write-Host "::group::moru $Words"
    & $Program $Root @Words 2>&1 | Tee-Object -Append "$Out\moru.txt" | Out-Host
    $code = $LASTEXITCODE
    Write-Host '::endgroup::'
    if ($code -ne 0) { throw "moru $Words ended with $code" }
}

# What Java takes the code page and its own folder for.
function Read-Java([string] $Java) {
    $said = & $Java '-XshowSettings:properties' -version 2>&1 | Out-String
    $said -split "`n" | Where-Object { $_ -match 'sun\.jnu\.encoding|java\.home|java\.version =|could not find|Error' } |
        ForEach-Object { Write-Host "    $($_.Trim())" }
    $said
}

# Mojang's Java for this version of the game, as it is on a Korean Windows.
function Get-KoreanJava([string] $Game, [int] $Major) {
    Invoke-Moru $Game, '--no-start'
    $bin = (Get-Item "$Root\store\runtimes\java-$Major*\bin" | Select-Object -First 1).FullName
    Write-Host "Java $Major as it comes, on this English Windows:"
    [void] (Read-Java "$bin\java.exe")
    foreach ($name in 'java.exe', 'javaw.exe') {
        $copy = Join-Path $Work $name
        Copy-Item "$bin\$name" $copy -Force
        & $Mt.FullName -nologo "-inputresource:$copy;#1" "-out:$Work\own.manifest" | Out-Host
        & $Mt.FullName -nologo -manifest "$Work\own.manifest" "$Work\korean.manifest" "-outputresource:$copy;#1" | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "$name keeps its manifest" }
        Copy-Item $copy "$bin\$name" -Force
    }
    Write-Host "Java $Major with the Korean code page:"
    $said = Read-Java "$bin\java.exe"
    if ($said -notmatch 'sun\.jnu\.encoding = MS949') { throw 'Windows does not take the code page from the manifest' }
    $bin
}

Add-Type -AssemblyName System.Drawing
function Save-Screen([string] $Name) {
    $screen = New-Object Drawing.Bitmap 1920, 1080
    [Drawing.Graphics]::FromImage($screen).CopyFromScreen(0, 0, 0, 0, $screen.Size)
    $screen.Save((Join-Path $Out "$Name.png"))
    $screen.Dispose()
}

$bin = Get-KoreanJava '1.20.1' 17
Invoke-Moru '1.20.1', 'forge', '--no-start'
Write-Host 'Forge is installed.'

# A graphics driver that draws with the processor.
$mesa = gh api repos/pal1000/mesa-dist-win/releases/latest --jq '.assets[] | select(.name | endswith("-release-msvc.7z")) | .browser_download_url'
Invoke-WebRequest $mesa -OutFile "$Work\mesa.7z"
7z x "$Work\mesa.7z" "-o$Work\mesa" -y | Out-Null
Get-ChildItem "$Work\mesa\x64\*.dll" | Where-Object Name -in 'opengl32.dll', 'libgallium_wgl.dll', 'libglapi.dll', 'dxil.dll' |
    Copy-Item -Destination $bin -PassThru | ForEach-Object { Write-Host "Mesa: $($_.Name)" }
$env:GALLIUM_DRIVER = 'llvmpipe'

$words = $Root, '1.20.1', 'forge', '--wait', '20', '--picture', "$Work\none.png"
$game = Start-Process $Program -ArgumentList $words -PassThru -NoNewWindow -RedirectStandardOutput "$Out\game.txt" -RedirectStandardError "$Out\game-errors.txt"
[void] $game.Handle # Keeps the exit code.
$seen = $false
for ($turn = 0; -not $game.WaitForExit(5000) -and $turn -lt 110; $turn++) {
    if (-not $seen) {
        $java = Get-CimInstance Win32_Process -Filter "Name = 'javaw.exe'" | Select-Object -First 1
        if ($java) { $seen = $true; Write-Host "started: $($java.ExecutablePath)" }
    }
    $isReady = Select-String -Path "$Out\game.txt" -Pattern '\] Ready' -Quiet
    if ($isReady) { Save-Screen "menu-$turn" } elseif ($turn % 6 -eq 5) { Save-Screen "loading-$turn" }
}
if (-not $game.HasExited) { $game.Kill($true) }
Get-Content "$Out\game.txt", "$Out\game-errors.txt" | Select-Object -Last 60 | Write-Host
Get-ChildItem "$Root\i" -Recurse -Filter '*.log' | ForEach-Object { Copy-Item $_.FullName "$Out\$($_.Directory.Name)-$($_.Name)" }
if (-not (Select-String -Path "$Out\game.txt" -Pattern '\] Ready' -Quiet)) { throw 'the main menu did not come' }
Write-Host 'The main menu is there.'

[void] (Get-KoreanJava '1.21.1' 21)
Invoke-Moru '1.21.1', 'neoforge', '--no-start'
Write-Host 'NeoForge is installed. Passed.'

# Does the installer give an app that starts and stays? Installs it without a
# question, lets it run for a minute and takes a picture of its window.
#
#   scripts/try-windows.ps1 -Installer moru_3.0.0_x64-setup.exe -Version 3.0.0 `
#     -Before moru_2.2.0_x64-setup.exe -Out pictures
#
# With -Before that version is installed first, used, and replaced the way the
# app's own updater replaces it: once in vain, which has to change nothing, and
# once for good. For a throwaway computer: it removes moru and its data.
param(
    [Parameter(Mandatory)] [string] $Installer,
    [Parameter(Mandatory)] [string] $Version,
    [string] $Before,
    [string] $Out = 'pictures',
    [int] $Seconds = 60
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$Entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\moru 2'
$Links = 'HKCU:\Software\Classes\moru'
$Data = Join-Path $env:LOCALAPPDATA 'gg.moru.workbench'
New-Item -ItemType Directory -Force $Out | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Window {
    [StructLayout(LayoutKind.Sequential)] public struct Box { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Box box);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr canvas, uint how);
}
'@

function Install([string] $File, [string[]] $How, [int] $Expected = 0) {
    Write-Host "Installing $(Split-Path $File -Leaf) $How"
    $setup = Start-Process $File -ArgumentList $How -PassThru
    [void] $setup.Handle # Without it the exit code is lost.
    # -Wait would also wait for the app the installer starts again.
    if (-not $setup.WaitForExit(180000)) { throw 'the installer did not end in three minutes' }
    if ($setup.ExitCode -ne $Expected) { throw "the installer ended with $($setup.ExitCode)" }
}

function Get-Folder { (Get-ItemProperty $Entry).InstallLocation.Trim('"') }

function Get-Program { Join-Path (Get-Folder) 'moru2.exe' }

function Assert-Version([string] $Expected) {
    $shown = (Get-ItemProperty $Entry).DisplayVersion
    if ($shown -ne $Expected) { throw "installed is $shown, not $Expected" }
}

# The whole window, also what lies outside a small screen. A window nothing
# was drawn into has one colour or two.
function Save-Picture([Diagnostics.Process] $App, [string] $Name) {
    $box = New-Object Window+Box
    [void] [Window]::GetWindowRect($App.MainWindowHandle, [ref] $box)
    $picture = New-Object Drawing.Bitmap ($box.Right - $box.Left), ($box.Bottom - $box.Top)
    $canvas = [Drawing.Graphics]::FromImage($picture)
    $device = $canvas.GetHdc()
    $drawn = [Window]::PrintWindow($App.MainWindowHandle, $device, 2)
    $canvas.ReleaseHdc($device)
    $picture.Save((Join-Path (Resolve-Path $Out) "$Name.png"))
    $colours = @{}
    for ($x = 4; $x -lt $picture.Width; $x += 6) {
        for ($y = 40; $y -lt $picture.Height; $y += 6) { $colours[$picture.GetPixel($x, $y).ToArgb()] = $true }
    }
    Write-Host "$Name`: $($picture.Width)x$($picture.Height), $($colours.Count) colours"
    if (-not $drawn -or $colours.Count -lt 12) { throw "$Name`: nothing is drawn in the window" }
}

# Runs on for $For seconds, shows a window and answers.
function Watch-App([Diagnostics.Process] $App, [string] $Name, [int] $For) {
    for ($second = 0; $second -lt $For; $second++) {
        Start-Sleep 1
        $App.Refresh()
        if ($App.HasExited) { throw "$Name`: ended by itself after $second s" }
    }
    if ($App.MainWindowHandle -eq [IntPtr]::Zero) { throw "$Name`: no window after $For s" }
    if (-not $App.Responding) { throw "$Name`: does not answer" }
    Save-Picture $App $Name
}

function Close-App([Diagnostics.Process] $App) {
    [void] $App.CloseMainWindow()
    if (-not $App.WaitForExit(15000)) { $App.Kill(); $App.WaitForExit() }
}

# A panic doesn't always end the app.
function Assert-Log([string] $Name) {
    $log = Join-Path (Get-Folder) 'moru2.log'
    if (-not (Test-Path $log)) { throw "$Name`: wrote no log" }
    Copy-Item $log (Join-Path $Out "$Name.log")
    Get-Content $log -Tail 40 | Write-Host
    if (Select-String -Path $log -Pattern 'panicked at' -Quiet) { throw "$Name`: panicked" }
}

function Get-Shortcuts([string] $Place) {
    @(Get-ChildItem ([Environment]::GetFolderPath($Place)) -Filter 'moru*.lnk' -Name)
}

# `moru://…` on a page opens this one, and the window that is there already.
function Assert-Links([Diagnostics.Process] $App, [string] $Name) {
    $opens = (Get-ItemProperty "$Links\shell\open\command").'(default)'
    $expected = '"{0}" --open "%1"' -f (Get-Program)
    if ($opens -ne $expected) { throw "$Name`: links open $opens" }
    Start-Process 'moru://modpack/modrinth/1KVo5zza'
    Start-Sleep 10
    $running = @(Get-Process moru2 -ErrorAction SilentlyContinue)
    if ($running.Count -ne 1 -or $running[0].Id -ne $App.Id) { throw "$Name`: after a link $($running.Count) of it run" }
    Save-Picture $App "$Name-link"
}

# Nothing of an older version is left, and people see it once, as `moru`.
function Assert-Tidy([string] $Name) {
    $left = Get-ChildItem (Get-Folder) -Name | Where-Object { $_ -notin 'moru2.exe', 'moru2.log', 'uninstall.exe' }
    if ($left) { throw "$Name`: left over are $left" }
    foreach ($place in 'Desktop', 'Programs') {
        $shortcuts = Get-Shortcuts $place
        if ("$shortcuts" -ne 'moru.lnk') { throw "$Name`: in $place are '$shortcuts'" }
    }
    $listed = (Get-ItemProperty $Entry).DisplayName
    if ($listed -ne 'moru') { throw "$Name`: Windows lists it as $listed" }
}

try {
    if ($Before) {
        Install $Before '/S'
        $app = Start-Process (Get-Program) -PassThru
        Watch-App $app 'before' 20
        Close-App $app
        $was = (Get-ItemProperty $Entry).DisplayVersion
        $program = (Get-FileHash (Get-Program)).Hash

        # What a person chose and had translated has to be there afterwards.
        $file = Join-Path $Data 'workbench.json'
        $kept = Get-Content $file -Raw | ConvertFrom-Json
        $kept.settings.ui_locale = 'ja'
        $settings = $kept | ConvertTo-Json -Depth 32
        $job = Join-Path $Data 'jobs\0123456789ab'
        New-Item -ItemType Directory -Force $job | Out-Null
        [IO.File]::WriteAllText("$job\job.json", (@{
            id = '0123456789ab'; modpack = 'C:\packs\a'; source = 'en_us'; target = 'ko_kr'
            model = 'openai/gpt'; state = 'completed'; created_ms = 1; updated_ms = 1
            options = @{ batch_size = 30; max_batch_chars = 8000; max_concurrent = 4; max_refine = 2; use_graph = $true }
        } | ConvertTo-Json))
        $translated = (Get-FileHash "$job\job.json").Hash

        # Settings the new version can't read keep it away.
        [IO.File]::WriteAllText($file, '{ "settings": ')
        Install $Installer '/S', '/UPDATE' -Expected 2
        Assert-Version $was
        if ((Get-FileHash (Get-Program)).Hash -ne $program) { throw 'refused: the program is another one' }
        foreach ($name in 'next', 'before') {
            if (Test-Path (Join-Path (Get-Folder) $name)) { throw "refused: $name is left" }
        }
        [IO.File]::WriteAllText($file, $settings)

        # The updater runs the installer with these; /R starts the app again.
        Install $Installer '/P', '/R', '/UPDATE'
        Assert-Version $Version
        $app = $null
        for ($second = 0; $second -lt 30 -and -not $app; $second++) {
            Start-Sleep 1
            $app = Get-Process moru2 -ErrorAction SilentlyContinue | Select-Object -First 1
        }
        if (-not $app) { throw 'updated: did not start again' }
        Watch-App $app 'updated' $Seconds
        Close-App $app
        Assert-Log 'updated'
        # All of it is as it was for whoever goes back. What somebody has seen may grow.
        $now = Get-Content $file -Raw | ConvertFrom-Json
        if ($now.installation_id -ne $kept.installation_id) { throw 'updated: the settings are gone' }
        foreach ($part in 'settings', 'later') {
            foreach ($name in $kept.$part.PSObject.Properties.Name | Where-Object { $_ -ne 'seen' }) {
                $is, $chosen = $now, $kept | ForEach-Object { ConvertTo-Json $_.$part.$name -Depth 32 -Compress }
                if ($is -cne $chosen) { throw "updated: $name is $is and was $chosen" }
            }
        }
        if ((Get-FileHash "$job\job.json").Hash -ne $translated) { throw 'updated: the job is another one' }
        Assert-Tidy 'updated'

        $folder = Get-Folder
        Start-Process (Join-Path $folder 'uninstall.exe') -ArgumentList '/S' -Wait
        for ($second = 0; $second -lt 30 -and (Test-Path $Entry); $second++) { Start-Sleep 1 }
        if (Test-Path $folder) { throw "uninstalled: $folder is still there" }
        if (Get-Shortcuts 'Desktop') { throw 'uninstalled: the shortcut is still there' }
        if (Test-Path $Links) { throw 'uninstalled: links still lead to it' }
        if (-not (Test-Path "$job\job.json")) { throw 'uninstalled: the translations are gone' }
        Remove-Item -Recurse -Force $Data
    }

    Install $Installer '/S'
    Assert-Version $Version
    $app = Start-Process (Get-Program) -PassThru
    Watch-App $app 'installed' $Seconds
    Assert-Links $app 'installed'
    Close-App $app
    Assert-Log 'installed'
    Assert-Tidy 'installed'
    Write-Host 'It starts, stays and shows its window.'
}
catch {
    # What the screen shows says more than the message.
    $screen = New-Object Drawing.Bitmap 1920, 1080
    [Drawing.Graphics]::FromImage($screen).CopyFromScreen(0, 0, 0, 0, $screen.Size)
    $screen.Save((Join-Path (Resolve-Path $Out) 'screen.png'))
    $logs = @(Join-Path $Data 'logs\moru.log')
    if (Test-Path $Entry) { $logs += Join-Path (Get-Folder) 'moru2.log' }
    foreach ($log in $logs) {
        if (Test-Path $log) { Copy-Item $log $Out; Get-Content $log -Tail 40 | Write-Host }
    }
    throw
}

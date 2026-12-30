# Tests an installer: silent installation, one minute of running, screenshots.
#
#   scripts/try-windows.ps1 -Installer moru_3.0.0_x64-setup.exe -Version 3.0.0 `
#     -Before moru_2.2.0_x64-setup.exe -Out pictures
#
# -Before: also tests the update from that version, once with unreadable settings (must change nothing).
# Removes moru and its data. For disposable machines only.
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
# Fabulously Optimized
$Packs = @{ modrinth = '1KVo5zza'; curseforge = '396246' }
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
    [void] $setup.Handle # Keeps the exit code.
    # -Wait would also wait for the restarted app.
    if (-not $setup.WaitForExit(180000)) { throw 'the installer did not end in three minutes' }
    if ($setup.ExitCode -ne $Expected) { throw "the installer ended with $($setup.ExitCode)" }
}

function Get-Folder { (Get-ItemProperty $Entry).InstallLocation.Trim('"') }

function Get-Program { Join-Path (Get-Folder) 'moru2.exe' }

function Assert-Version([string] $Expected) {
    $shown = (Get-ItemProperty $Entry).DisplayVersion
    if ($shown -ne $Expected) { throw "installed is $shown, not $Expected" }
}

# Captures the whole window, including parts outside the screen. An empty window has one or two colors.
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

# The app must run for $For seconds with a responding window.
function Watch-App([Diagnostics.Process] $App, [string] $Name, [int] $For) {
    for ($second = 0; $second -lt $For; $second++) {
        Start-Sleep 1
        $App.Refresh()
        if ($App.HasExited) { throw "$Name`: exited after $second s" }
    }
    if ($App.MainWindowHandle -eq [IntPtr]::Zero) { throw "$Name`: no window after $For s" }
    if (-not $App.Responding) { throw "$Name`: does not answer" }
    Save-Picture $App $Name
}

function Close-App([Diagnostics.Process] $App) {
    [void] $App.CloseMainWindow()
    if (-not $App.WaitForExit(15000)) { $App.Kill(); $App.WaitForExit() }
}

# A panic does not always terminate the app.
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

# moru:// links must open the modpack in the running window.
function Assert-Links([string[]] $Sites) {
    $opens = (Get-ItemProperty "$Links\shell\open\command").'(default)'
    $expected = '"{0}" --open "%1"' -f (Get-Program)
    if ($opens -ne $expected) { throw "links open $opens" }
    # The app must be past its first question to show a modpack.
    $file = Join-Path $env:USERPROFILE 'moru\settings.json'
    $settings = Get-Content $file -Raw | ConvertFrom-Json -AsHashtable
    $settings.side = 'play'
    $settings.language = 'ko'
    $settings | ConvertTo-Json -Depth 32 | Set-Content $file

    $app = Start-Process (Get-Program) -PassThru
    Watch-App $app 'opened' 10
    foreach ($site in $Sites) {
        Start-Process "moru://pack/$site/$($Packs[$site])"
        Start-Sleep 10
        $running = @(Get-Process moru2 -ErrorAction SilentlyContinue)
        if ($running.Count -ne 1 -or $running[0].Id -ne $app.Id) { throw "$site`: $($running.Count) instances after opening a link" }
        Save-Picture $app "link-$site"
    }
    Close-App $app
    Assert-Log 'opened'
    if (Select-String -Path (Join-Path $Out 'opened.log') -Pattern 'a link leads nowhere' -Quiet) { throw 'a link did not find its modpack' }
}

# No files of an older version. One entry, named moru.
function Assert-Tidy([string] $Name) {
    $left = Get-ChildItem (Get-Folder) -Name | Where-Object { $_ -notin 'moru2.exe', 'moru2.log', 'uninstall.exe' }
    if ($left) { throw "$Name`: remaining files: $left" }
    foreach ($place in 'Desktop', 'Programs') {
        $shortcuts = Get-Shortcuts $place
        if ("$shortcuts" -ne 'moru.lnk') { throw "$Name`: shortcuts in ${place}: '$shortcuts'" }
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

        # Settings and translation jobs must be kept.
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

        # The update must fail if the settings cannot be read.
        [IO.File]::WriteAllText($file, '{ "settings": ')
        Install $Installer '/S', '/UPDATE' -Expected 2
        Assert-Version $was
        if ((Get-FileHash (Get-Program)).Hash -ne $program) { throw 'refused: the program has changed' }
        foreach ($name in 'next', 'before') {
            if (Test-Path (Join-Path (Get-Folder) $name)) { throw "refused: $name is left" }
        }
        [IO.File]::WriteAllText($file, $settings)

        # Options of the app's updater. /R restarts the app.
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
        # What the installer had to wait for, in the log of moru 2.
        Select-String -Path (Join-Path $Data 'logs\moru.log') -Pattern '^installer' | ForEach-Object { Write-Host $_.Line }
        # Settings used by moru 2 must be unchanged, except 'seen'.
        $now = Get-Content $file -Raw | ConvertFrom-Json
        if ($now.installation_id -ne $kept.installation_id) { throw 'updated: the settings are gone' }
        foreach ($part in 'settings', 'later') {
            foreach ($name in $kept.$part.PSObject.Properties.Name | Where-Object { $_ -ne 'seen' }) {
                $is, $chosen = $now, $kept | ForEach-Object { ConvertTo-Json $_.$part.$name -Depth 32 -Compress }
                if ($is -cne $chosen) { throw "updated: $name is $is and was $chosen" }
            }
        }
        if ((Get-FileHash "$job\job.json").Hash -ne $translated) { throw 'updated: the job has changed' }
        Assert-Tidy 'updated'

        # Someone signed in to Microsoft. Uninstalling must sign out.
        $id = '555d2168225a11febb534044cc5470d2'
        $accounts = Join-Path $env:USERPROFILE 'moru\accounts.json'
        New-Item -ItemType Directory -Force (Split-Path $accounts) | Out-Null
        ConvertTo-Json -InputObject @(@{ uuid = $id; name = 'Steve'; skin = $null }) | Set-Content $accounts -Encoding ascii
        cmdkey "/generic:minecraft:$id.moru" /user:moru /pass:token | Out-Null
        if (-not (cmdkey /list | Select-String "minecraft:$id")) { throw 'updated: the sign-in was not stored' }

        $folder = Get-Folder
        Start-Process (Join-Path $folder 'uninstall.exe') -ArgumentList '/S' -Wait
        for ($second = 0; $second -lt 30 -and (Test-Path $Entry); $second++) { Start-Sleep 1 }
        if (Test-Path $folder) { throw "uninstalled: $folder is still there" }
        if (Get-Shortcuts 'Desktop') { throw 'uninstalled: the shortcut is still there' }
        if (Test-Path $Links) { throw 'uninstalled: links are still registered' }
        if (-not (Test-Path "$job\job.json")) { throw 'uninstalled: the translations are gone' }
        if (cmdkey /list | Select-String "minecraft:$id") { throw 'uninstalled: still signed in to Microsoft' }
        Remove-Item $accounts
        Remove-Item -Recurse -Force $Data
    }

    Install $Installer '/S'
    Assert-Version $Version
    # Prints what the app includes: Mangchi, the key for CurseForge.
    $said = Join-Path (Resolve-Path $Out) 'check.log'
    $check = Start-Process (Get-Program) -ArgumentList '--check' -PassThru -Wait -RedirectStandardOutput $said
    Get-Content $said | Write-Host
    if ($check.ExitCode -ne 0) { throw "check: ended with $($check.ExitCode)" }
    $app = Start-Process (Get-Program) -PassThru
    Watch-App $app 'installed' $Seconds
    Close-App $app
    Assert-Log 'installed'
    $sites = @('modrinth')
    if (Select-String -Path $said -Pattern 'with a key for CurseForge' -Quiet) { $sites += 'curseforge' }
    Assert-Links $sites
    Assert-Tidy 'installed'

    # Something reads the program during an update, as virus scanners do. The installer must wait for it.
    $before = Join-Path (Get-Folder) 'before'
    $reader = [IO.File]::Open((Get-Program), 'Open', 'Read', 'ReadWrite')
    try {
        Write-Host "Installing $(Split-Path $Installer -Leaf) while the app is being read"
        $setup = Start-Process $Installer -ArgumentList '/S', '/UPDATE' -PassThru
        [void] $setup.Handle
        for ($second = 0; $second -lt 120 -and -not (Test-Path $before) -and -not $setup.HasExited; $second++) { Start-Sleep 1 }
        Start-Sleep 3
    }
    finally { $reader.Dispose() }
    if (-not $setup.WaitForExit(60000)) { throw 'read: the installer did not end' }
    if ($setup.ExitCode -ne 0) { throw "read: the installer ended with $($setup.ExitCode)" }
    $waited = Select-String -Path (Join-Path (Get-Folder) 'moru2.log') -Pattern '^installer.*was replaced after' | Select-Object -Last 1
    if (-not $waited) { throw 'read: the installer did not wait' }
    Write-Host $waited.Line
    Write-Host 'Passed.'
}
catch {
    # Screenshot and logs for the failure.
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

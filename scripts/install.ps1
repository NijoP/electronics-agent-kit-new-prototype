# EAK release installer for Windows x64 (Windows PowerShell 5.1 or PowerShell 7). Installs the prebuilt `eak`
# CLI (+ `eak-mcp`) and the desktop app (the release's per-user NSIS setup) from a GitHub release, after
# checking every file against the release's SHA256SUMS.
#
#   irm https://raw.githubusercontent.com/NijoP/electronics-agent-kit-new-prototype/main/scripts/install.ps1 | iex
#   & .\scripts\install.ps1 update            (from a clone, or a downloaded copy of this file)
#
# Usage: install.ps1 [COMMAND] [-Version TAG] [-CliOnly] [-Force]
#   install    install the latest release, or the one named by -Version (default command)
#   update     move an existing install to the latest release (or -Version); keeps the old one for rollback
#   rollback   switch back to the version that was active before the last install/update
#   uninstall  remove what this installer installed and the EAK app (never your projects or settings)
#   status     print the installed version, the rollback version and where things are
# Under `irm | iex` there are no arguments: use environment variables instead:
#   EAK_COMMAND=update|rollback|uninstall|status, EAK_VERSION=v0.2.0-rc.1, EAK_CLI_ONLY=1, EAK_FORCE=1,
#   EAK_UNINSTALL=1 (= uninstall), EAK_REPO=owner/name, EAK_HOME (default %LOCALAPPDATA%\EAK-release),
#   GITHUB_TOKEN or GH_TOKEN (optional, lifts the GitHub API rate limit),
#   EAK_ASSET_DIR=<dir> (use release files from this directory instead of downloading; used by CI).
# Packages are UNSIGNED: SmartScreen may warn; the SHA-256 check is the integrity guarantee. Never launches the app.
# Sets $LASTEXITCODE (0 ok, 1 failed) instead of exiting, so it is safe under `| iex`.

function Invoke-EakInstaller([string[]] $argv) {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }

  $repo = if ($env:EAK_REPO) { $env:EAK_REPO } else { 'NijoP/electronics-agent-kit-new-prototype' }
  $root = if ($env:EAK_HOME) { $env:EAK_HOME } else { Join-Path $env:LOCALAPPDATA 'EAK-release' }
  $versions = Join-Path $root 'versions'
  $bin = Join-Path $root 'bin'
  $raw = "https://raw.githubusercontent.com/$repo/main/scripts/install.ps1"
  $cmd = if ($env:EAK_COMMAND) { $env:EAK_COMMAND } elseif ($env:EAK_UNINSTALL -eq '1') { 'uninstall' } else { 'install' }
  $version = $env:EAK_VERSION
  $cliOnly = $env:EAK_CLI_ONLY -eq '1'
  $force = $env:EAK_FORCE -eq '1'
  $cliAsset = 'eak-cli-windows-x86_64.zip'
  $deskAsset = 'eak-windows-x86_64-setup.exe'
  $srcInfo = Join-Path $env:LOCALAPPDATA 'Programs\EAK\source-install.info'
  $lock = $null; $tmp = $null; $stage = $null

  function Say($m) { Write-Host $m }
  function Fail([string] $m, [string[]] $more = @()) { throw ((@($m) + ($more | ForEach-Object { "    $_" })) -join "`n") }
  function Get-Link($name) {
    $f = Join-Path $root "$name.txt"
    if (Test-Path $f) { $t = (Get-Content $f -Raw).Trim(); if ($t -and (Test-Path (Join-Path $versions $t))) { return $t } }
    return ''
  }
  function Set-Link($name, $tag) { Set-Content -Path (Join-Path $root "$name.txt") -Value $tag -Encoding ascii }
  function Test-Desktop($tag) { Test-Path (Join-Path $versions "$tag\$deskAsset") }
  function Find-App {
    $keys = @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*')
    foreach ($p in (Get-ItemProperty $keys -ErrorAction SilentlyContinue)) { if ($p.DisplayName -eq 'EAK') { return $p } }
    return $null
  }
  function Get-AppDir {
    $app = Find-App
    if ($app -and $app.InstallLocation) { return $app.InstallLocation.Trim('"') }
    return (Join-Path $env:LOCALAPPDATA 'EAK')
  }
  function Edit-UserPath([bool] $add) {
    $cur = [Environment]::GetEnvironmentVariable('Path', 'User')
    $parts = @(($cur -split ';') | Where-Object { $_ -and ($_.TrimEnd('\') -ne $bin.TrimEnd('\')) })
    if ($add) { $parts = @($bin) + $parts }
    [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')
    if ($add -and (($env:Path -split ';') -notcontains $bin)) { $env:Path = "$bin;$env:Path" }
  }
  # Makes versions\$tag active: runs its desktop setup (if it has one), then puts its CLI in $bin.
  function Enable-Version($tag) {
    $v = Join-Path $versions $tag
    if (Test-Desktop $tag) {
      Get-Process -Name 'eak-desktop' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
      $p = Start-Process -FilePath (Join-Path $v $deskAsset) -ArgumentList '/S' -Wait -PassThru
      if ($p.ExitCode -ne 0) { Fail "the EAK $tag desktop setup exited with code $($p.ExitCode)" }
      if (-not (Test-Path (Join-Path (Get-AppDir) 'eak-desktop.exe'))) { Fail "the EAK $tag desktop setup finished but eak-desktop.exe was not found" }
    }
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    foreach ($b in 'eak.exe', 'eak-mcp.exe') {
      $dst = Join-Path $bin $b
      Copy-Item (Join-Path $v "bin\$b") "$dst.new" -Force
      # A running exe cannot be overwritten but can be renamed: move it aside first.
      Remove-Item "$dst.old" -Force -ErrorAction SilentlyContinue
      if (Test-Path $dst) { Move-Item $dst "$dst.old" -Force }
      Move-Item "$dst.new" $dst -Force
      Remove-Item "$dst.old" -Force -ErrorAction SilentlyContinue
    }
    Edit-UserPath $true
    Set-Link 'current' $tag
  }

  try {
    for ($i = 0; $i -lt $argv.Count; $i++) {
      $a = $argv[$i]
      switch -regex ($a) {
        '^(install|update|rollback|uninstall|status)$' { $cmd = $a; continue }
        '^--?uninstall$' { $cmd = 'uninstall'; continue }
        '^--?version$' { if ($i + 1 -ge $argv.Count) { Fail '-Version needs a release tag, e.g. -Version v0.2.0-rc.1' }; $i++; $version = $argv[$i]; continue }
        '^--?cli-?only$' { $cliOnly = $true; continue }
        '^--?force$' { $force = $true; continue }
        '^--?no-?launch$' { continue } # accepted for older callers: this installer never launches the app
        '^(-h|--?help)$' {
          if ($PSCommandPath) { Get-Content $PSCommandPath -TotalCount 21 | ForEach-Object { $_ -replace '^# ?', '' } }
          else { Say 'Usage: install.ps1 [install|update|rollback|uninstall|status] [-Version TAG] [-CliOnly] [-Force] (docs/INSTALL.md)' }
          $global:LASTEXITCODE = 0; return
        }
        default { Fail "unknown argument '$a'" @('Run with -Help to see the commands and options.') }
      }
    }
    if ($cmd -notmatch '^(install|update|rollback|uninstall|status)$') { Fail "unknown command '$cmd' (install, update, rollback, uninstall or status)" }
    if ($repo -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') { Fail "EAK_REPO must look like owner/name, got '$repo'" }
    if ($version -match '^\d') { $version = "v$version" }
    if ($version -and $version -notmatch '^[A-Za-z0-9._-]+$') { Fail "invalid release tag '$version'" }

    if ($PSVersionTable.PSEdition -eq 'Core' -and -not $IsWindows) { Fail 'this script is for Windows; on Linux and macOS use scripts/install.sh' }
    if (-not [Environment]::Is64BitOperatingSystem) { Fail '32-bit Windows is not supported (x64 only)' }
    if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64' -and $env:PROCESSOR_ARCHITECTURE -ne 'ARM64') { Fail "unsupported CPU architecture $($env:PROCESSOR_ARCHITECTURE) (x64 only)" }

    if ($cmd -eq 'status') {
      $cur = Get-Link 'current'
      if (-not $cur) { Say 'installed: none' } else {
        Say "installed: $cur"
        Say "previous: $(Get-Link 'previous')"
        Say ("components: cli" + $(if (Test-Desktop $cur) { ' desktop' } else { '' }))
        Say "cli: $bin\eak.exe $bin\eak-mcp.exe"
        Say "files: $root"
      }
      $app = Find-App
      if ($app) { Say "desktop: EAK $($app.DisplayVersion) in $(Get-AppDir)" }
      if (Test-Path $srcInfo) { Say "note: a source-built EAK is also installed (record: $srcInfo)" }
      $global:LASTEXITCODE = 0; return
    }

    if ($cmd -eq 'uninstall') {
      $found = $false
      $app = Find-App
      if ($app) {
        $dir = Get-AppDir
        Get-Process -Name 'eak-desktop' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        $un = Join-Path $dir 'uninstall.exe'
        if (Test-Path $un) {
          $p = Start-Process -FilePath $un -ArgumentList '/S', "_?=$dir" -Wait -PassThru
          if ($p.ExitCode -ne 0) { Fail "the EAK uninstaller exited with code $($p.ExitCode)" }
          Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
        }
        # `_?=` makes the uninstaller wait but may leave the Apps entry behind.
        Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' -ErrorAction SilentlyContinue |
          Where-Object { (Get-ItemProperty $_.PSPath).DisplayName -eq 'EAK' } | Remove-Item -Force -ErrorAction SilentlyContinue
        $found = $true
      }
      Edit-UserPath $false
      if (Test-Path $root) { Remove-Item -Recurse -Force $root; $found = $true }
      if ($found) { Say 'EAK removed. Your projects and settings were not touched.' } else { Say 'EAK is not installed; nothing was removed.' }
      if (Test-Path $srcInfo) { Say "A source-built EAK is still installed in $(Split-Path $srcInfo); remove it with: `$env:EAK_INSTALL_MODE='source'; `$env:EAK_UNINSTALL=1; irm https://raw.githubusercontent.com/$repo/main/install.ps1 | iex" }
      $global:LASTEXITCODE = 0; return
    }

    New-Item -ItemType Directory -Force -Path $versions | Out-Null
    $lockPath = Join-Path $root '.lock'
    try { New-Item -ItemType Directory -Path $lockPath -ErrorAction Stop | Out-Null; $lock = $lockPath }
    catch { Fail 'another EAK install is running' @("If none is, remove the stale lock: Remove-Item -Recurse '$lockPath'") }
    $cur = Get-Link 'current'

    if ($cmd -eq 'rollback') {
      $prev = Get-Link 'previous'
      if (-not $cur) { Fail 'EAK is not installed by this installer; there is nothing to roll back' }
      if (-not $prev) { Fail 'no previous version is kept, so there is nothing to roll back to' @('One is kept after an install or update that changes the version.') }
      Say "Rolling back EAK $cur -> $prev"
      try { Enable-Version $prev } catch { $e = $_.Exception.Message; try { Enable-Version $cur } catch { }; Fail "rollback failed ($e); EAK $cur is still active" }
      Set-Link 'previous' $cur
      Say "EAK $prev is active again. Run 'rollback' once more to return to $cur."
      $global:LASTEXITCODE = 0; return
    }

    Say "EAK installer: $cmd on windows-x86_64"
    if ($cmd -eq 'update') {
      if (-not $cur) { Fail 'EAK is not installed by this installer, so there is nothing to update' @("Install it with: irm $raw | iex") }
      if (-not (Test-Desktop $cur)) { $cliOnly = $true } # an update keeps the components the install has
    }
    if (Test-Path $srcInfo) { Fail "a source-built EAK is already installed (record: $srcInfo)" @('Both would put eak.exe on your PATH. Remove it first: $env:EAK_INSTALL_MODE=''source''; $env:EAK_UNINSTALL=1; irm https://raw.githubusercontent.com/' + $repo + '/main/install.ps1 | iex') }
    if (-not (Get-Command Get-FileHash -ErrorAction SilentlyContinue)) { Fail 'Get-FileHash is missing (PowerShell 4 or newer is required)' }
    if (-not (Get-Command Expand-Archive -ErrorAction SilentlyContinue)) { Fail 'Expand-Archive is missing (PowerShell 5 or newer is required)' }

    if ($env:EAK_ASSET_DIR) { $tag = if ($version) { $version } else { 'local' }; $force = $true; Say "using local release files in $($env:EAK_ASSET_DIR) (as $tag)" }
    elseif ($version) { $tag = $version }
    else {
      $h = @{ 'User-Agent' = 'eak-installer' }
      $tok = if ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } else { $env:GH_TOKEN }
      if ($tok) { $h['Authorization'] = "Bearer $tok" }
      # EAK_RELEASES_JSON (a saved releases API response) lets CI test this lookup.
      if ($env:EAK_RELEASES_JSON) { $rels = Get-Content -Raw $env:EAK_RELEASES_JSON | ConvertFrom-Json }
      else {
        try { $rels = Invoke-RestMethod -UseBasicParsing -Uri "https://api.github.com/repos/$repo/releases?per_page=30" -Headers $h }
        catch { Fail "could not query the GitHub releases API for $repo ($($_.Exception.Message))" @('Check your network, or pin a version: $env:EAK_VERSION=''v0.2.0-rc.1'' (GITHUB_TOKEN lifts a rate limit).') }
      }
      $first = @($rels | Where-Object { -not $_.draft -and $_.tag_name -match '^v\d' })[0]
      if (-not $first) { Fail "no versioned EAK release (tag v*) is published in $repo" }
      $tag = $first.tag_name
    }
    Say "release: $tag (active now: $(if ($cur) { $cur } else { 'none' }))"
    if ($tag -eq $cur -and -not $force) {
      Say "EAK $tag is already installed and active; nothing to do (-Force reinstalls it)."
      $global:LASTEXITCODE = 0; return
    }

    # Download and verify everything before anything is changed.
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('eak-install-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    function Get-Asset($n) {
      $out = Join-Path $tmp $n
      if ($env:EAK_ASSET_DIR) { Copy-Item (Join-Path $env:EAK_ASSET_DIR $n) $out -ErrorAction Stop }
      else { Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/$repo/releases/download/$tag/$n" -OutFile $out -Headers @{ 'User-Agent' = 'eak-installer' } }
    }
    try { Get-Asset 'SHA256SUMS' } catch { Fail "release $tag was not found, or it has no SHA256SUMS" @("See https://github.com/$repo/releases. Nothing was changed.") }
    $sums = @{}
    foreach ($l in (Get-Content (Join-Path $tmp 'SHA256SUMS'))) { $f = $l.Trim() -split '\s+', 2; if ($f.Count -eq 2) { $sums[$f[1].TrimStart('*')] = $f[0].ToLower() } }
    $assets = @($cliAsset); if (-not $cliOnly) { $assets += $deskAsset }
    foreach ($a in $assets) {
      Say "downloading $a"
      try { Get-Asset $a } catch { Fail "release $tag has no file $a for windows-x86_64" @('Nothing was changed.') }
      if (-not $sums.ContainsKey($a)) { Fail "SHA256SUMS of $tag has no entry for $a" @('Nothing was changed.') }
      $got = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $a)).Hash.ToLower()
      if ($got -ne $sums[$a]) { Fail "SHA-256 mismatch for $a" @("expected $($sums[$a])", "got      $got", 'The file is corrupt or was tampered with. Nothing was changed.') }
      Say "  sha256 OK $got"
    }

    # Stage the new version (the active one is untouched).
    $stage = Join-Path $versions ".stage-$PID"
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path (Join-Path $stage 'bin') | Out-Null
    try { Expand-Archive -Path (Join-Path $tmp $cliAsset) -DestinationPath (Join-Path $stage 'bin') -Force } catch { Fail "could not unpack $cliAsset" @('Nothing was changed.') }
    foreach ($b in 'eak.exe', 'eak-mcp.exe') { if (-not (Test-Path (Join-Path $stage "bin\$b"))) { Fail "$cliAsset has no $b" @('Nothing was changed.') } }
    $p = Start-Process -FilePath (Join-Path $stage 'bin\eak.exe') -ArgumentList '--help' -Wait -PassThru -NoNewWindow `
      -RedirectStandardOutput (Join-Path $tmp 'help.out') -RedirectStandardError (Join-Path $tmp 'help.err')
    if ($p.ExitCode -ne 0) { Fail "the $tag eak CLI does not run on this machine ('eak --help' exited $($p.ExitCode))" @('Nothing was changed.') }
    if (-not $cliOnly) { Copy-Item (Join-Path $tmp $deskAsset) (Join-Path $stage $deskAsset) }
    Set-Content -Path (Join-Path $stage 'RELEASE') -Encoding ascii -Value "tag=$tag`nrepo=$repo`ninstalled_at=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))"

    # Switch.
    $dest = Join-Path $versions $tag
    $old = $null
    if (Test-Path $dest) { $old = Join-Path $versions ".old-$PID"; Move-Item $dest $old }
    Move-Item $stage $dest; $stage = $null
    try { Enable-Version $tag }
    catch {
      $e = $_.Exception.Message
      Remove-Item -Recurse -Force $dest -ErrorAction SilentlyContinue
      if ($old) { Move-Item $old $dest }
      if ($cur) { try { Enable-Version $cur } catch { }; Fail "could not activate $tag ($e); EAK $cur is still the active version" }
      Remove-Item (Join-Path $root 'current.txt') -Force -ErrorAction SilentlyContinue
      Fail "could not activate $tag ($e); the EAK CLI is not installed"
    }
    if ($old) { Remove-Item -Recurse -Force $old -ErrorAction SilentlyContinue }
    if ($cur -and $cur -ne $tag) { Set-Link 'previous' $cur }
    $prev = Get-Link 'previous'
    Get-ChildItem $versions -Directory | Where-Object { $_.Name -ne $tag -and $_.Name -ne $prev -and -not $_.Name.StartsWith('.') } |
      Remove-Item -Recurse -Force -ErrorAction SilentlyContinue

    Say ''
    Say ("EAK $tag is installed" + $(if ($prev) { " (rollback keeps $prev)." } else { '.' }))
    Say "  CLI: $bin\eak.exe and $bin\eak-mcp.exe (on your user PATH; open a new terminal to use it)"
    if (-not $cliOnly) { Say "  Desktop app: EAK in the Start menu ($(Get-AppDir)\eak-desktop.exe)" }
    Say "  Update: `$env:EAK_COMMAND='update'; irm $raw | iex"
    Say "  Roll back: `$env:EAK_COMMAND='rollback'; irm $raw | iex"
    Say "  Uninstall: `$env:EAK_COMMAND='uninstall'; irm $raw | iex   (or Settings > Apps > EAK for the app only)"
    $global:LASTEXITCODE = 0
  } catch {
    Write-Host "`neak-install: ERROR: $($_.Exception.Message)" -ForegroundColor Red
    $global:LASTEXITCODE = 1
  } finally {
    foreach ($d in @($stage, $tmp, $lock)) { if ($d) { Remove-Item -Recurse -Force $d -ErrorAction SilentlyContinue } }
  }
}

Invoke-EakInstaller $args
if ($MyInvocation.MyCommand.Path) { exit $LASTEXITCODE }

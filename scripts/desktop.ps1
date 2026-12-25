param([ValidateSet('dev', 'build', 'check', 'test', 'debug')][string]$Action = 'dev')
$ErrorActionPreference = 'Stop'
$taskProjectRoot = Split-Path $PSScriptRoot -Parent
Set-Location -LiteralPath $taskProjectRoot
$taskToolRoots = @(Join-Path $taskProjectRoot '.desktop-tools')
if (Get-Command git -ErrorAction SilentlyContinue) {
  $taskGitDir = & git rev-parse --path-format=absolute --git-common-dir 2>$null
  if ($LASTEXITCODE -eq 0) {
    $taskToolRoots += Join-Path (Split-Path $taskGitDir -Parent) '.desktop-tools'
  }
}
foreach ($taskTools in $taskToolRoots) {
  $taskLocalCargo = Join-Path $taskTools 'cargo'
  if (Test-Path -LiteralPath (Join-Path $taskLocalCargo 'bin\cargo.exe')) {
    $env:CARGO_HOME = $taskLocalCargo
    $env:RUSTUP_HOME = Join-Path $taskTools 'rustup'
    $env:PATH = (Join-Path $taskLocalCargo 'bin') + ';' + $env:PATH
    break
  }
}
$taskVcVars = $taskToolRoots | ForEach-Object { Join-Path $_ 'vs\VC\Auxiliary\Build\vcvars64.bat' } |
  Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if ($taskVcVars) {
  $taskCompilerEnvironment = & $env:COMSPEC /d /s /c "`"$taskVcVars`" >nul && set"
  foreach ($taskLine in $taskCompilerEnvironment) {
    $taskSeparator = $taskLine.IndexOf('=')
    if ($taskSeparator -gt 0) { [Environment]::SetEnvironmentVariable($taskLine.Substring(0, $taskSeparator), $taskLine.Substring($taskSeparator + 1), 'Process') }
  }
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Install Rust (MSVC) and Microsoft C++ Build Tools first.' }
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_HTTP_MULTIPLEXING = 'false'
switch ($Action) {
  'check' { & cargo check --manifest-path src-tauri/Cargo.toml }
  'test' {
    & cargo test --manifest-path src-tauri/Cargo.toml
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & (Join-Path $PSScriptRoot 'prepare-peripheral-runtime.ps1') -Test
  }
  'debug' { & cargo build --manifest-path src-tauri/Cargo.toml }
  'dev' {
    & (Join-Path $PSScriptRoot 'prepare-peripheral-runtime.ps1')
    & (Join-Path $PSScriptRoot 'pnpm.cmd') exec tauri dev
  }
  'build' {
    $taskVersion = (Get-Content -Raw -LiteralPath (Join-Path $taskProjectRoot 'package.json') | ConvertFrom-Json).version
    $taskTauriConfig = Get-Content -Raw -LiteralPath (Join-Path $taskProjectRoot 'src-tauri/tauri.conf.json') | ConvertFrom-Json
    if ($taskVersion -notmatch '^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.+-]+)?$' -or $taskTauriConfig.version -ne $taskVersion) {
      throw 'The release version must match in package.json and src-tauri/tauri.conf.json.'
    }
    $taskPnpm = Join-Path $PSScriptRoot 'pnpm.cmd'
    $taskKey = if ($env:AGENT_ISLAND_SIGNING_KEY_PATH) { [IO.Path]::GetFullPath($env:AGENT_ISLAND_SIGNING_KEY_PATH) }
               else { Join-Path $env:LOCALAPPDATA 'AgentIsland\ReleaseSigning\agent-island.key' }
    $taskPublicKey = "$taskKey.pub"
    if (-not $env:AGENT_ISLAND_SIGNING_KEY_PATH -and -not (Test-Path -LiteralPath $taskKey) -and -not (Test-Path -LiteralPath $taskPublicKey)) {
      New-Item -ItemType Directory -Force -Path (Split-Path -Parent $taskKey) | Out-Null
      & $taskPnpm exec tauri signer generate --ci --write-keys $taskKey | Out-Null
      if ($LASTEXITCODE -ne 0) { throw 'Could not create the local update signing key.' }
    }
    if (-not (Test-Path -LiteralPath $taskKey -PathType Leaf) -or -not (Test-Path -LiteralPath $taskPublicKey -PathType Leaf)) {
      throw "Both local update signing key files are required at $taskKey and $taskPublicKey. Restore the existing key to keep installed clients eligible for updates."
    }
    $env:AGENT_ISLAND_UPDATE_PUBLIC_KEY = (Get-Content -Raw -LiteralPath $taskPublicKey).Trim()
    & (Join-Path $PSScriptRoot 'prepare-mijia-runtime.ps1')
    & (Join-Path $PSScriptRoot 'prepare-peripheral-runtime.ps1')
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    & $taskPnpm exec tauri build --target x86_64-pc-windows-msvc --bundles nsis --config src-tauri/tauri.mijia-bundle.conf.json
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $taskRelease = Join-Path $taskProjectRoot "release/$taskVersion"
    $taskTargetRoot = if ($env:CARGO_TARGET_DIR) { [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) }
                      else { Join-Path $taskProjectRoot 'src-tauri\target' }
    $taskNativeRelease = Join-Path $taskTargetRoot 'x86_64-pc-windows-msvc\release'
    $taskInstaller = Join-Path $taskNativeRelease "bundle/nsis/$($taskTauriConfig.productName)_${taskVersion}_x64-setup.exe"
    if (-not (Test-Path -LiteralPath $taskInstaller -PathType Leaf)) {
      throw "The installer for $taskVersion was not built at $taskInstaller."
    }
    & $taskPnpm exec tauri signer sign --private-key-path $taskKey --app-version $taskVersion $taskInstaller | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Could not sign the installer for $taskVersion." }
    New-Item -ItemType Directory -Force -Path $taskRelease | Out-Null
    $taskReleaseInstaller = Join-Path $taskRelease "Agent-Island_${taskVersion}_x64-setup.exe"
    Copy-Item -LiteralPath $taskInstaller -Destination $taskReleaseInstaller -Force
    Copy-Item -LiteralPath "$taskInstaller.sig" -Destination "$taskReleaseInstaller.sig" -Force
    $taskPortablePath = Join-Path $taskRelease 'Agent-Island.exe'
    try { Copy-Item -LiteralPath (Join-Path $taskNativeRelease 'agent-island.exe') -Destination $taskPortablePath -Force }
    catch [System.IO.IOException] {
      $taskPortablePath = Join-Path $taskRelease ("Agent-Island_${taskVersion}_" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.exe')
      Copy-Item -LiteralPath (Join-Path $taskNativeRelease 'agent-island.exe') -Destination $taskPortablePath
      Write-Output ('Saved updated portable application: ' + $taskPortablePath)
    }
    Copy-Item -LiteralPath (Join-Path $taskProjectRoot '.desktop-tools/csharp-helper') -Destination $taskRelease -Recurse -Force
    Write-Output ('Release directory: ' + $taskRelease)
    foreach ($taskArtifact in (Get-ChildItem -LiteralPath $taskRelease -Filter '*.exe')) {
      $taskStream = [IO.File]::OpenRead($taskArtifact.FullName)
      $taskHasher = [Security.Cryptography.SHA256]::Create()
      try { $taskDigest = ($taskHasher.ComputeHash($taskStream) | ForEach-Object { $_.ToString('x2') }) -join ''; Write-Output ($taskArtifact.Name + ' SHA256 ' + $taskDigest) }
      finally { $taskStream.Dispose(); $taskHasher.Dispose() }
    }
  }
}
exit $LASTEXITCODE

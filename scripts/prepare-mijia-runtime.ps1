$ErrorActionPreference = 'Stop'
$mijiaProjectRoot = Split-Path $PSScriptRoot -Parent
$mijiaRuntimeRoot = Join-Path $mijiaProjectRoot '.desktop-tools\mijia-runtime'
$mijiaRuntimeDir = Join-Path $mijiaRuntimeRoot 'python'
$mijiaRequirements = Join-Path $PSScriptRoot 'mijia-requirements.txt'
$mijiaArchiveName = 'cpython-3.12.16+20261211-x86_64-pc-windows-msvc-install_only_stripped.tar.gz'
$mijiaArchiveUrl = 'https://github.com/astral-sh/python-build-standalone/releases/download/20261211/' + [Uri]::EscapeDataString($mijiaArchiveName)
$mijiaArchiveHash = '7e10570ab4d0c7b21560f86ddf8b2214f4192a9ec4428c57b8250adab68755cd'
$mijiaArchive = Join-Path $mijiaRuntimeRoot $mijiaArchiveName
$mijiaMarker = Join-Path $mijiaRuntimeDir '.build-id'
$mijiaBuildId = $mijiaArchiveHash + ':' + (Get-FileHash -LiteralPath $mijiaRequirements -Algorithm SHA256).Hash +
    ':' + (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash

function Remove-RuntimeDirectory([string]$Directory) {
  if (-not (Test-Path -LiteralPath $Directory)) { return }
  $mijiaResolved = Get-Item -LiteralPath (Resolve-Path -LiteralPath $Directory).ProviderPath
  $mijiaAllowedRoot = (Resolve-Path -LiteralPath $mijiaRuntimeRoot).ProviderPath + '\'
  if (-not $mijiaResolved.FullName.StartsWith($mijiaAllowedRoot, [StringComparison]::OrdinalIgnoreCase) -or
      ($mijiaResolved.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw "Unsafe runtime staging path: $Directory"
  }
  Remove-Item -LiteralPath $mijiaResolved.FullName -Recurse -Force
}

if ((Test-Path -LiteralPath (Join-Path $mijiaRuntimeDir 'python.exe')) -and
    (Test-Path -LiteralPath $mijiaMarker) -and
    (Get-Content -LiteralPath $mijiaMarker -Raw).Trim() -eq $mijiaBuildId) {
  Write-Output 'Using the prepared Mi Home Python runtime.'
  return
}

New-Item -ItemType Directory -Force -Path $mijiaRuntimeRoot | Out-Null
if (-not (Test-Path -LiteralPath $mijiaArchive) -or
    (Get-FileHash -LiteralPath $mijiaArchive -Algorithm SHA256).Hash -ne $mijiaArchiveHash) {
  Invoke-WebRequest -UseBasicParsing -Uri $mijiaArchiveUrl -OutFile $mijiaArchive
}
if ((Get-FileHash -LiteralPath $mijiaArchive -Algorithm SHA256).Hash -ne $mijiaArchiveHash) {
  throw 'The CPython archive checksum does not match.'
}

Remove-RuntimeDirectory $mijiaRuntimeDir
& tar.exe -xzf $mijiaArchive -C $mijiaRuntimeRoot
if ($LASTEXITCODE -ne 0) { throw 'Could not extract the CPython archive.' }

$mijiaPython = Join-Path $mijiaRuntimeDir 'python.exe'
& $mijiaPython -I -B -m pip --isolated --disable-pip-version-check --no-input install --no-compile --no-warn-script-location --requirement $mijiaRequirements
if ($LASTEXITCODE -ne 0) { throw 'Could not install the bundled Mi Home dependencies.' }
& $mijiaPython -I -B -m pip check
if ($LASTEXITCODE -ne 0) { throw 'The bundled Mi Home dependencies are incomplete.' }
& $mijiaPython -I -B -c "from importlib.metadata import version; from miio.miioprotocol import MiIOProtocol; assert version('python-miio') == '0.5.12'"
if ($LASTEXITCODE -ne 0) { throw 'The bundled Mi Home runtime failed its import check.' }
# pip's launchers have absolute paths to the build machine. The app calls python.exe directly.
Remove-RuntimeDirectory (Join-Path $mijiaRuntimeDir 'Scripts')
Set-Content -LiteralPath $mijiaMarker -Value $mijiaBuildId -Encoding ASCII

# Use an active Node installation, or the desktop app's bundled runtime.
$ErrorActionPreference = 'Stop'
$originalPath = $env:Path
$runtimeRoot = Join-Path $env:USERPROFILE '.cache\codex-runtimes\codex-primary-runtime\dependencies'
$bundledNode = Join-Path $runtimeRoot 'node\bin\node.exe'
$bundledPnpm = Join-Path $runtimeRoot 'bin\fallback\pnpm.cmd'
try {
    $nodeReady = $false
    if (Get-Command node -ErrorAction SilentlyContinue) {
        $nodeVersion = & node --version 2>$null
        $nodeReady = $LASTEXITCODE -eq 0 -and "$nodeVersion" -match '^v\d+'
    }
    if (-not $nodeReady -and (Test-Path -LiteralPath $bundledNode)) {
        $env:Path = (Split-Path $bundledNode) + [IO.Path]::PathSeparator + $originalPath
    }
    if (Test-Path -LiteralPath $bundledPnpm) {
        & $bundledPnpm @args
    } elseif (Get-Command pnpm -ErrorAction SilentlyContinue) {
        & pnpm @args
    } else {
        throw 'Please install Node.js 22.12+ and pnpm, then run pnpm install.'
    }
    $resultCode = $LASTEXITCODE
} finally {
    $env:Path = $originalPath
}
exit $resultCode

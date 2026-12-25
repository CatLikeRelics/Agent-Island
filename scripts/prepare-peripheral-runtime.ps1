param([switch]$Test)

$ErrorActionPreference = 'Stop'
$taskProject = Split-Path $PSScriptRoot -Parent
$taskTools = Join-Path $taskProject '.desktop-tools'
$taskSdk = Join-Path $taskTools 'dotnet/dotnet.exe'
if (-not (Test-Path -LiteralPath $taskSdk)) {
  $taskSystemSdk = Get-Command dotnet -CommandType Application -ErrorAction SilentlyContinue
  if (-not $taskSystemSdk) { throw 'Install the .NET 10 SDK to build the Windows peripheral helper.' }
  $taskSdk = $taskSystemSdk.Source
}
$taskSdks = & $taskSdk --list-sdks
if ($LASTEXITCODE -ne 0 -or -not ($taskSdks -match '^10\.')) {
  throw 'The Windows peripheral helper requires the .NET 10 SDK.'
}

$taskModule = Join-Path $taskProject 'modules/csharp-helper/AgentIsland.CSharpHelper.csproj'
$taskOutput = Join-Path $taskTools 'csharp-helper'
& $taskSdk publish $taskModule -c Release -r win-x64 --self-contained -o $taskOutput
if ($LASTEXITCODE -ne 0) { throw "Peripheral helper publish failed ($LASTEXITCODE)." }
if ($Test) {
  & (Join-Path $taskOutput 'AgentIsland.CSharpHelper.exe') --self-test
  if ($LASTEXITCODE -ne 0) { throw "Peripheral helper tests failed ($LASTEXITCODE)." }
}

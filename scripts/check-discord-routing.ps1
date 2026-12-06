param([string]$ComposePath = (Join-Path $PSScriptRoot '../docker-compose.yml'))
$ErrorActionPreference = 'Stop'
$composeText = Get-Content -LiteralPath $ComposePath -Raw
$backendBlock = [regex]::Match($composeText, '(?ms)^  backend:\r?\n.*?(?=^  frontend:|\z)').Value
if (-not $backendBlock) { throw 'Backend service block not found.' }
$families = @('HOURLY_DELTA', 'SPOT_WHALE', 'SHORT_TOXIC', 'CONTRACT_WHALE', 'TOF_ANOMALY', 'MARKET_STRUCTURE')
foreach ($family in $families) {
    $key = "${family}_DISCORD_WEBHOOK_URL"
    $expected = $key + ': ${' + $key + ':-}'
    $count = [regex]::Matches($backendBlock, '(?m)^\s+' + [regex]::Escape($expected) + '\s*$').Count
    if ($count -ne 1) { throw "Missing or duplicate independent webhook passthrough: $key" }
}
if ($backendBlock -match 'https://(?:discord\.com|discordapp\.com)/api/webhooks/') {
    throw 'A Discord credential must not be stored in compose.'
}
if ($backendBlock -notmatch 'READ_ONLY:\s*"true"') { throw 'Read-only safety boundary missing.' }
Write-Output 'PASS: six independent Discord webhook settings; no embedded credentials; read-only boundary retained.'

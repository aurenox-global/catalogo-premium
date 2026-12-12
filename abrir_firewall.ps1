$ErrorActionPreference='Stop'
$nombre='Catalogo Premium (movil)'
if (-not (Get-NetFirewallRule -DisplayName $nombre -ErrorAction SilentlyContinue)) {
  New-NetFirewallRule -DisplayName $nombre -Direction Inbound -Protocol TCP -LocalPort 8765-8774 -Action Allow -Profile Any | Out-Null
}

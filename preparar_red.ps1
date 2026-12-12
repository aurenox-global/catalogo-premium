$ErrorActionPreference='SilentlyContinue'
$nombre='Catalogo Premium (movil)'
if (-not (Get-NetFirewallRule -DisplayName $nombre -ErrorAction SilentlyContinue)) {
  New-NetFirewallRule -DisplayName $nombre -Direction Inbound -Protocol TCP -LocalPort 8765-8774 -Action Allow -Profile Any | Out-Null
}
Get-NetConnectionProfile | ForEach-Object {
  if ($_.NetworkCategory -eq 'Public') {
    Set-NetConnectionProfile -InterfaceIndex $_.InterfaceIndex -NetworkCategory Private
  }
}
Write-Host 'Red preparada: firewall abierto y red en Privada. Puedes cerrar esta ventana.'
Start-Sleep -Seconds 3

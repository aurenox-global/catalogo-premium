$d = "C:\Users\zota\Documents\STUDIO\Catalogo_Rust\dist"
$zip = Join-Path $d "Catalogo_Premium_0.3.80_completo.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
$archivos = @(
  (Join-Path $d "Catalogo.exe"),
  (Join-Path $d "Catalogo.sig"),
  (Join-Path $d "Catalogo.apk"),
  (Join-Path $d "GeneradorLicencias.apk"),
  (Join-Path $d "LEEME.txt")
)
Compress-Archive -Path $archivos -DestinationPath $zip -CompressionLevel Optimal
Write-Output ("tamano " + [math]::Round((Get-Item $zip).Length / 1MB, 2) + " MB")

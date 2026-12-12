$d = "C:\Users\zota\Documents\STUDIO\Catalogo_Rust\dist"
$zip = Join-Path $d "Catalogo_Premium.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $d "Catalogo.exe"), (Join-Path $d "Catalogo.sig"), (Join-Path $d "Catalogo.apk") -DestinationPath $zip -CompressionLevel Optimal
Write-Output ("tamano " + [math]::Round((Get-Item $zip).Length / 1MB, 2) + " MB")

Add-Type -AssemblyName System.Drawing
$src = [System.Drawing.Image]::FromFile("C:\Users\zota\Documents\STUDIO\Catalogo_Rust\capturas\carpetas2.png")
$rect = New-Object System.Drawing.Rectangle 30, 172, 545, 490
$dst = New-Object System.Drawing.Bitmap $rect.Width, $rect.Height
$g = [System.Drawing.Graphics]::FromImage($dst)
$g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $rect.Width, $rect.Height), $rect, [System.Drawing.GraphicsUnit]::Pixel)
$dst.Save("C:\Users\zota\Documents\STUDIO\Catalogo_Rust\capturas\carpetas_detalle.png", [System.Drawing.Imaging.ImageFormat]::Png)
$src.Dispose(); $g.Dispose(); $dst.Dispose()
Write-Output "listo"

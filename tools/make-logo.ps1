# Draws the Rustcrosoft Store logo: a white gear with a download arrow cut out of it,
# on an indigo rounded square. Writes assets\logo.png (512 px), assets\logo-64.png
# and assets\app.ico (16-256 px, each size drawn separately so it stays sharp).
Add-Type -AssemblyName System.Drawing
$root = Split-Path $PSScriptRoot -Parent
$assets = Join-Path $root 'assets'
New-Item -ItemType Directory -Force $assets | Out-Null

function New-Logo([int]$S) {
    $bmp = New-Object Drawing.Bitmap $S, $S, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([Drawing.Color]::Transparent)

    # Rounded square with a diagonal indigo gradient.
    $r = $S * 0.225
    $bg = New-Object Drawing.Drawing2D.GraphicsPath
    $bg.AddArc(0, 0, 2 * $r, 2 * $r, 180, 90)
    $bg.AddArc($S - 2 * $r, 0, 2 * $r, 2 * $r, 270, 90)
    $bg.AddArc($S - 2 * $r, $S - 2 * $r, 2 * $r, 2 * $r, 0, 90)
    $bg.AddArc(0, $S - 2 * $r, 2 * $r, 2 * $r, 90, 90)
    $bg.CloseFigure()
    $grad = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF 0, 0), (New-Object Drawing.PointF $S, $S), ([Drawing.Color]::FromArgb(255, 124, 131, 253)), ([Drawing.Color]::FromArgb(255, 67, 56, 202))
    $g.FillPath($grad, $bg)

    # Gear: 8 trapezoid teeth around a solid disc.
    $c = $S / 2
    $ro = $S * 0.355   # tip of the teeth
    $rr = $S * 0.285   # root between teeth
    $n = 8
    $pts = New-Object System.Collections.Generic.List[Drawing.PointF]
    for ($i = 0; $i -lt 720; $i++) {
        $a = $i / 720.0 * 2 * [Math]::PI
        $t = (($a / (2 * [Math]::PI)) * $n + 0.5) % 1.0
        # 0..1 position inside one tooth period: flat top, sloped sides, flat root.
        $h = if ($t -lt 0.18) { 0 } elseif ($t -lt 0.30) { ($t - 0.18) / 0.12 } elseif ($t -lt 0.62) { 1 } elseif ($t -lt 0.74) { 1 - ($t - 0.62) / 0.12 } else { 0 }
        $rad = $rr + ($ro - $rr) * $h
        $pts.Add((New-Object Drawing.PointF ($c + $rad * [Math]::Cos($a)), ($c + $rad * [Math]::Sin($a))))
    }
    $gear = New-Object Drawing.Drawing2D.GraphicsPath ([Drawing.Drawing2D.FillMode]::Alternate)
    $gear.AddPolygon($pts.ToArray())

    # Download arrow, cut out of the gear (Alternate fill makes it a hole).
    $sw = $S * 0.085          # shaft width
    $top = $c - $S * 0.17
    $neck = $c + $S * 0.005
    $tip = $c + $S * 0.165
    $hw = $S * 0.15           # half width of the arrow head
    $arrow = [Drawing.PointF[]]@(
        (New-Object Drawing.PointF ($c - $sw / 2), $top),
        (New-Object Drawing.PointF ($c + $sw / 2), $top),
        (New-Object Drawing.PointF ($c + $sw / 2), $neck),
        (New-Object Drawing.PointF ($c + $hw), $neck),
        (New-Object Drawing.PointF $c, $tip),
        (New-Object Drawing.PointF ($c - $hw), $neck),
        (New-Object Drawing.PointF ($c - $sw / 2), $neck)
    )
    $gear.AddPolygon($arrow)
    $g.FillPath([Drawing.Brushes]::White, $gear)

    $g.Dispose()
    return $bmp
}

function Get-PngBytes($bmp) {
    $ms = New-Object IO.MemoryStream
    $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    return , $ms.ToArray()
}

$big = New-Logo 512
$big.Save((Join-Path $assets 'logo.png'), [Drawing.Imaging.ImageFormat]::Png)
$big.Dispose()
$small = New-Logo 64
$small.Save((Join-Path $assets 'logo-64.png'), [Drawing.Imaging.ImageFormat]::Png)
$small.Dispose()

# .ico with PNG-compressed images (supported since Windows Vista).
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($s in $sizes) { $b = New-Logo $s; , (Get-PngBytes $b); $b.Dispose() }
$ms = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $ms
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]; $len = $images[$i].Length
    $dim = if ($s -ge 256) { 0 } else { $s }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32); $w.Write([UInt32]$len); $w.Write([UInt32]$offset)
    $offset += $len
}
foreach ($img in $images) { $w.Write($img) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $assets 'app.ico'), $ms.ToArray())
Write-Host "Wrote logo.png, logo-64.png and app.ico to $assets"

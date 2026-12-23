# Generate into a fresh build staging directory only.
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$logo=[Drawing.Image]::FromFile((Join-Path $PSScriptRoot '..\assets\logo.png'))
try {
    foreach($size in 44,50,150){
        $path=Join-Path $Directory "Logo$size.png"
        $bitmap=[Drawing.Bitmap]::new($logo,$size,$size)
        try {
            $stream=[IO.File]::Open($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write)
            try{$bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)}finally{$stream.Dispose()}
        } finally {$bitmap.Dispose()}
    }
} finally {$logo.Dispose()}

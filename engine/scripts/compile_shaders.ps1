$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$ShaderDir = Join-Path $Root "shaders/src"
$OutDir = Join-Path $Root "shaders/compiled"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

glslc `
    (Join-Path $ShaderDir "mesh3d.vert") `
    -o (Join-Path $OutDir "mesh3d_vert.spv")

glslc `
    (Join-Path $ShaderDir "mesh3d.frag") `
    -o (Join-Path $OutDir "mesh3d_frag.spv")

glslc `
    (Join-Path $ShaderDir "debug_line.vert") `
    -o (Join-Path $OutDir "debug_line_vert.spv")

glslc `
    (Join-Path $ShaderDir "debug_line.frag") `
    -o (Join-Path $OutDir "debug_line_frag.spv")

glslc `
    (Join-Path $ShaderDir "transparent3d.vert") `
    -o (Join-Path $OutDir "transparent3d_vert.spv")

glslc `
    (Join-Path $ShaderDir "transparent3d.frag") `
    -o (Join-Path $OutDir "transparent3d_frag.spv")

glslc `
    (Join-Path $ShaderDir "lit3d.vert") `
    -o (Join-Path $OutDir "lit3d_vert.spv")

glslc `
    (Join-Path $ShaderDir "lit3d.frag") `
    -o (Join-Path $OutDir "lit3d_frag.spv")

glslc `
    (Join-Path $ShaderDir "ui2d.vert") `
    -o (Join-Path $OutDir "ui2d_vert.spv")

glslc `
    (Join-Path $ShaderDir "ui2d.frag") `
    -o (Join-Path $OutDir "ui2d_frag.spv")

glslc `
    (Join-Path $ShaderDir "skybox.vert") `
    -o (Join-Path $OutDir "skybox_vert.spv")

glslc `
    (Join-Path $ShaderDir "skybox.frag") `
    -o (Join-Path $OutDir "skybox_frag.spv")

glslc `
    (Join-Path $ShaderDir "text_ui2d.vert") `
    -o (Join-Path $OutDir "text_ui2d_vert.spv")

glslc `
    (Join-Path $ShaderDir "text_ui2d.frag") `
    -o (Join-Path $OutDir "text_ui2d_frag.spv")

glslc `
    (Join-Path $ShaderDir "text_3d.vert") `
    -o (Join-Path $OutDir "text_3d_vert.spv")

glslc `
    (Join-Path $ShaderDir "text_3d.frag") `
    -o (Join-Path $OutDir "text_3d_frag.spv")
glslc (Join-Path $ShaderDir "pbr3d.vert") -o (Join-Path $OutDir "pbr3d_vert.spv")
if ($LASTEXITCODE -ne 0) { throw "Pbr3D vertex shader compilation failed" }
glslc (Join-Path $ShaderDir "pbr3d.frag") -o (Join-Path $OutDir "pbr3d_frag.spv")
if ($LASTEXITCODE -ne 0) { throw "Pbr3D fragment shader compilation failed" }
glslc (Join-Path $ShaderDir "skinned_pbr3d.vert") -o (Join-Path $OutDir "skinned_pbr3d_vert.spv")
if ($LASTEXITCODE -ne 0) { throw "SkinnedPbr3D vertex shader compilation failed" }
glslc (Join-Path $ShaderDir "skinned_pbr3d.frag") -o (Join-Path $OutDir "skinned_pbr3d_frag.spv")
if ($LASTEXITCODE -ne 0) { throw "SkinnedPbr3D fragment shader compilation failed" }
Write-Host "Shaders compiled to $OutDir"

# Verifica las reglas de dependencia entre crates de docs/ARCHITECTURE.md.
# Falla (exit 1) si un crate no esta declarado, si hay una arista no permitida o si hay un ciclo.
# Solo texto ASCII a proposito: Windows PowerShell 5.1 lee el fichero como ANSI sin BOM.

$ErrorActionPreference = 'Stop'

# Aristas permitidas: crate -> crates internos de los que puede depender.
# app-shell puede depender de cualquier crate declarado en este mapa.
$allowed = [ordered]@{
    'osvj-diagnostics'   = @()
    'osvj-project-model' = @()
    'osvj-transport'     = @('osvj-project-model', 'osvj-diagnostics')
    'osvj-project-format'= @('osvj-project-model', 'osvj-diagnostics')
    'osvj-video-io'      = @('osvj-diagnostics', 'osvj-dxv')
    'osvj-audio-engine'  = @('osvj-transport', 'osvj-diagnostics')
    'osvj-render-graph'  = @('osvj-diagnostics')
    'osvj-effects'       = @('osvj-render-graph', 'osvj-project-model', 'osvj-diagnostics')
    'osvj-media-library' = @('osvj-render-graph', 'osvj-project-model', 'osvj-video-io', 'osvj-diagnostics')
    'osvj-output-mapping'= @('osvj-render-graph', 'osvj-project-model', 'osvj-diagnostics')
    'osvj-control-midi'  = @('osvj-project-model', 'osvj-diagnostics')
    'osvj-control-osc'   = @('osvj-project-model', 'osvj-diagnostics')
    'osvj-dmx'           = @('osvj-project-model', 'osvj-diagnostics')
    'osvj-recording'     = @('osvj-render-graph', 'osvj-video-io', 'osvj-audio-engine', 'osvj-project-model', 'osvj-diagnostics')
    'osvj-plugin-api'    = @('osvj-project-model', 'osvj-diagnostics')
    'osvj-dxv'           = @()
}

# app-shell es el composition root: puede depender de todos los demas.
$allowed['osvj-app-shell'] = @($allowed.Keys)

$json = & cargo metadata --no-deps --format-version 1
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata ha fallado' }
$metadata = $json | ConvertFrom-Json

$errors = New-Object System.Collections.Generic.List[string]
$graph = @{}

foreach ($package in $metadata.packages) {
    $name = $package.name

    if (-not $allowed.Contains($name)) {
        $errors.Add("crate no declarado en docs/ARCHITECTURE.md: $name")
        continue
    }

    $internal = @(
        $package.dependencies |
            Where-Object { $_.name -like 'osvj-*' } |
            ForEach-Object { $_.name } |
            Sort-Object -Unique
    )
    $graph[$name] = $internal

    foreach ($dep in $internal) {
        if ($dep -eq 'osvj-app-shell') {
            $errors.Add("$name depende de app-shell, prohibido: app-shell es composition root")
            continue
        }
        if ($allowed[$name] -notcontains $dep) {
            $errors.Add("arista no permitida: $name -> $dep")
        }
    }
}

# Deteccion de ciclos (DFS con estados blanco/gris/negro).
$state = @{}
foreach ($name in $graph.Keys) { $state[$name] = 0 }
$stack = New-Object System.Collections.Generic.List[string]

function Visit([string] $node) {
    $state[$node] = 1
    $stack.Add($node)

    foreach ($dep in @($graph[$node])) {
        if (-not $graph.ContainsKey($dep)) { continue }
        if ($state[$dep] -eq 1) {
            $cycle = ($stack -join ' -> ') + " -> $dep"
            $script:errors.Add("ciclo de dependencias: $cycle")
        }
        elseif ($state[$dep] -eq 0) {
            Visit $dep
        }
    }

    $stack.RemoveAt($stack.Count - 1)
    $state[$node] = 2
}

foreach ($name in @($graph.Keys)) {
    if ($state[$name] -eq 0) { Visit $name }
}

if ($errors.Count -gt 0) {
    Write-Host 'Arquitectura: FALLO' -ForegroundColor Red
    foreach ($e in $errors) { Write-Host "  - $e" -ForegroundColor Red }
    exit 1
}

Write-Host ("Arquitectura: OK ({0} crates, {1} aristas internas)" -f `
    $graph.Count, (($graph.Values | ForEach-Object { $_.Count } | Measure-Object -Sum).Sum)) `
    -ForegroundColor Green

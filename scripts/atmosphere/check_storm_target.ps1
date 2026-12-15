#Requires -Version 7.0
<#
.SYNOPSIS
Run sequential R08 acceptance on one exact discrete Vulkan adapter.
.DESCRIPTION
Requires Windows, Rust/Cargo, Git, Python 3.11+, an empty output directory and
exclusive use of the selected GPU. All Cargo runs use release and --locked.
Each process has separate stdout/stderr logs and a checked exit code. Failed
independent fixtures do not prevent the remaining fixtures from being recorded.
No software fallback is selected. Interactive success remains a manual decision.
.EXAMPLE
pwsh -File scripts/atmosphere/check_storm_target.ps1 -AdapterName "NVIDIA GeForce RTX 4090" -OutputDirectory output/storm-target
.EXAMPLE
pwsh -File scripts/atmosphere/check_storm_target.ps1 -AdapterName "NVIDIA GeForce RTX 4090" -OutputDirectory output/storm-target-live -Interactive
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string] $AdapterName,

    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string] $OutputDirectory,

    [string] $PythonExecutable = 'python',
    [switch] $Interactive
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This acceptance entry point requires Windows.' }
if ([string]::IsNullOrWhiteSpace($AdapterName)) { throw 'AdapterName must be an exact nonempty Vulkan adapter name.' }
if ([string]::IsNullOrWhiteSpace($OutputDirectory)) { throw 'OutputDirectory must be an empty directory path.' }

$repository = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$output = [IO.Path]::GetFullPath($OutputDirectory, (Get-Location).Path)
if ((Test-Path -LiteralPath $output) -and @(Get-ChildItem -LiteralPath $output -Force).Count -ne 0) {
    throw "OutputDirectory must be empty so stale evidence cannot pass: $output"
}
[void][IO.Directory]::CreateDirectory($output)
$logs = Join-Path $output 'logs'
[void][IO.Directory]::CreateDirectory($logs)
$capture = Join-Path $output 'capture-r08'
$manifestPath = Join-Path $output 'target_acceptance.json'
$utf8 = [Text.UTF8Encoding]::new($false)
$steps = [Collections.Generic.List[object]]::new()
$report = [ordered]@{
    schema = 'lithium-storm-target-r08-v1'
    started_utc = [DateTime]::UtcNow.ToString('o')
    finished_utc = $null
    requested_adapter = $AdapterName
    requested_backend = 'Vulkan'
    source_commit = $null
    source_worktree_dirty = $null
    source_status_pathspec = @()
    powershell_version = $PSVersionTable.PSVersion.ToString()
    os = [Runtime.InteropServices.RuntimeInformation]::OSDescription
    status = 'running'
    automated_passed = $false
    failure = $null
    steps = $steps
    claims = [ordered]@{
        exact_discrete_vulkan_q12_passed = $false
        field_parity_passed = $false
        blas_tlas_ray_query_executed = $false
        r08_sequential_capture_verified = $false
        storm_transport_uses_ray_query_backend = $false
        measured_DAC_latency = $false
        measured_RTX_FPS = $false
    }
    manual = [ordered]@{
        requested = [bool]$Interactive
        launch_attempted = $false
        process_exit_code = $null
        passed = $null
        adapter_selection = 'Live viewer default; inspect its runtime log and record the observed adapter.'
        note = 'Resize, minimization, DPI transitions and listening require human assessment. A clean process exit is not acceptance.'
    }
    artifacts = @()
}

function Save-Report {
    [IO.File]::WriteAllText($manifestPath, ($report | ConvertTo-Json -Depth 16) + "`n", $utf8)
}

function Resolve-Application([string] $Name) {
    $command = Get-Command -Name $Name -CommandType Application -ErrorAction Stop | Select-Object -First 1
    return $command.Source
}

function Invoke-Recorded {
    param(
        [string] $Name,
        [string] $Executable,
        [string[]] $Arguments,
        [bool] $Required = $true
    )
    $stdout = Join-Path $logs "$Name.stdout.log"
    $stderr = Join-Path $logs "$Name.stderr.log"
    $step = [ordered]@{
        name = $Name
        executable = $Executable
        arguments = $Arguments
        required = $Required
        stdout = [IO.Path]::GetRelativePath($output, $stdout)
        stderr = [IO.Path]::GetRelativePath($output, $stderr)
        started_utc = [DateTime]::UtcNow.ToString('o')
        elapsed_seconds = $null
        exit_code = $null
        status = 'running'
        process_error = $null
        validation_error = $null
    }
    $steps.Add($step)
    Save-Report
    Write-Host "Running $Name; logs: $logs"
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $Executable
    $start.WorkingDirectory = $repository
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    $outFile = [IO.File]::Create($stdout)
    $errFile = [IO.File]::Create($stderr)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $started = $false
    try {
        $started = $process.Start()
        if (-not $started) { throw "Process did not start: $Executable" }
        # Drain both pipes concurrently; large compiler logs cannot deadlock a GPU job.
        $outCopy = $process.StandardOutput.BaseStream.CopyToAsync($outFile)
        $errCopy = $process.StandardError.BaseStream.CopyToAsync($errFile)
        $process.WaitForExit()
        $outCopy.GetAwaiter().GetResult()
        $errCopy.GetAwaiter().GetResult()
        $step.exit_code = $process.ExitCode
        $step.status = if ($process.ExitCode -eq 0) { 'passed' } else { 'failed' }
    }
    catch {
        $step.status = 'failed'
        $step.process_error = $_.Exception.Message
    }
    finally {
        if ($started -and -not $process.HasExited) {
            $process.Kill($true)
            $process.WaitForExit()
        }
        $outFile.Dispose()
        $errFile.Dispose()
        $process.Dispose()
        $watch.Stop()
        $step.elapsed_seconds = $watch.Elapsed.TotalSeconds
        Save-Report
    }
    Write-Host "$Name completed: $($step.status), exit $($step.exit_code)"
    return $step
}

function Read-CheckedJson {
    param([System.Collections.IDictionary] $Step, [string] $Path, [scriptblock] $Validate)
    if ($Step.status -ne 'passed') { return $null }
    try {
        $document = [IO.File]::ReadAllText($Path) | ConvertFrom-Json -ErrorAction Stop
        & $Validate $document
        return $document
    }
    catch {
        $Step.status = 'failed'
        $Step.validation_error = $_.Exception.Message
        Save-Report
        Write-Warning "$($Step.name) report rejected: $($Step.validation_error)"
        return $null
    }
}

function Get-CargoArguments([string] $Example, [string[]] $ProgramArguments) {
    return @('run', '--release', '--locked', '-p', 'lithium-render', '--example', $Example, '--') + $ProgramArguments
}

try {
    Save-Report
    $cargo = Resolve-Application 'cargo'
    $rustc = Resolve-Application 'rustc'
    $git = Resolve-Application 'git'
    $python = Resolve-Application $PythonExecutable
    $null = Invoke-Recorded 'cargo-version' $cargo @('--version')
    $null = Invoke-Recorded 'rustc-version' $rustc @('-Vv')
    $null = Invoke-Recorded 'python-version' $python @('-c', 'import platform,sys; print(platform.python_version()); sys.exit(0 if sys.version_info >= (3,11) else "Python 3.11+ is required")')
    $revision = Invoke-Recorded 'git-revision' $git @('rev-parse', 'HEAD')
    $statusArguments = @('status', '--porcelain', '--untracked-files=all')
    $relativeOutput = [IO.Path]::GetRelativePath($repository, $output)
    if (-not ([IO.Path]::IsPathRooted($relativeOutput)) -and $relativeOutput -ne '..' -and -not ($relativeOutput.StartsWith('..' + [IO.Path]::DirectorySeparatorChar))) {
        # Output was admitted empty. Exclude only the evidence this run creates;
        # otherwise an in-repository destination would make every clean run dirty.
        $report.source_status_pathspec = @('.', (':(exclude,literal)' + $relativeOutput.Replace('\', '/')))
        $statusArguments += @('--') + $report.source_status_pathspec
    }
    $worktree = Invoke-Recorded 'git-worktree' $git $statusArguments
    if (@($steps | Where-Object { $_.status -ne 'passed' }).Count -ne 0) {
        throw 'Toolchain or source provenance checks failed; inspect their retained logs.'
    }
    $report.source_commit = [IO.File]::ReadAllText((Join-Path $output $revision.stdout)).Trim()
    $report.source_worktree_dirty = [IO.File]::ReadAllText((Join-Path $output $worktree.stdout)).Length -ne 0

    $inventory = Invoke-Recorded 'adapter-inventory' $cargo (Get-CargoArguments 'cm_rtx_check' @('--list'))
    $null = Read-CheckedJson $inventory (Join-Path $output $inventory.stdout) {
        param($document)
        if ($document.executed -ne $false) { throw 'Inventory must not claim a ray-query execution.' }
        $matching = @($document.adapters | Where-Object {
            $_.name -ceq $AdapterName -and $_.backend -ceq 'Vulkan' -and $_.device_type -ceq 'DiscreteGpu'
        })
        if ($matching.Count -ne 1) { throw 'Exact adapter name must identify one discrete Vulkan device.' }
    }

    $q12 = Invoke-Recorded 'q12-hardware' $cargo (Get-CargoArguments 'cm_hardware_check' @($AdapterName))
    $report.claims.exact_discrete_vulkan_q12_passed = $q12.status -eq 'passed'

    $field = Invoke-Recorded 'field-parity' $cargo (Get-CargoArguments 'storm_field_check' @('--adapter', $AdapterName))
    $fieldJson = Read-CheckedJson $field (Join-Path $output $field.stdout) {
        param($document)
        if ($document.adapter -cne $AdapterName -or $document.backend -cne 'Vulkan' -or $document.device_type -cne 'DiscreteGpu') {
            throw 'Field solver ran on a different adapter or backend.'
        }
        if ($document.growth_authority -cne 'binary64-cpu' -or @($document.fixtures).Count -ne 3) {
            throw 'Field report does not contain the three declared parity fixtures.'
        }
        foreach ($fixture in $document.fixtures) {
            $relativeError = $fixture.relative_max_difference
            if ($fixture.converged -ne $true -or $null -eq $relativeError -or -not ([double]::IsFinite([double]$relativeError)) -or [double]$relativeError -lt 0 -or [double]$relativeError -gt 0.0001) {
                throw 'GPU field parity failed its convergence or error limit.'
            }
        }
    }
    $report.claims.field_parity_passed = $null -ne $fieldJson

    $rtx = Invoke-Recorded 'rtx-ray-query' $cargo (Get-CargoArguments 'cm_rtx_check' @('--adapter', $AdapterName))
    $rtxJson = Read-CheckedJson $rtx (Join-Path $output $rtx.stdout) {
        param($document)
        if ($document.executed -ne $true -or $document.adapter -cne $AdapterName -or $document.backend -cne 'Vulkan' -or $document.device_type -cne 'DiscreteGpu') {
            throw 'No actual BLAS/TLAS ray-query execution on the requested adapter was recorded.'
        }
        if ($document.rays -ne 8 -or $document.hits -ne 5 -or $document.misses -ne 3 -or $document.candidate_budget_per_ray -ne 64) {
            throw 'Ray-query fixture counts differ from the declared bounded CPU parity fixture.'
        }
        $parameterError = $document.max_parameter_error
        if ($document.experimental_ray_query -ne $true -or $document.candidates -lt $document.hits -or $document.candidates -ge 512 -or $null -eq $parameterError -or -not ([double]::IsFinite([double]$parameterError)) -or [double]$parameterError -lt 0 -or [double]$parameterError -gt 0.00001) {
            throw 'Ray-query feature, candidate budget or CPU parameter parity was not verified.'
        }
        if ($document.storm_transport_uses_this_backend -ne $false) { throw 'Standalone ray-query evidence cannot claim storm transport integration.' }
    }
    $report.claims.blas_tlas_ray_query_executed = $null -ne $rtxJson
    if ($null -ne $rtxJson) {
        Copy-Item -LiteralPath (Join-Path $output $rtx.stdout) -Destination (Join-Path $output 'rtx_ray_query_report.json')
    }

    $viewer = Invoke-Recorded 'storm-capture-r08' $cargo (Get-CargoArguments 'cm_storm_viewer' @('--capture', $capture, '--adapter', $AdapterName, '--seed', '7'))
    $captureJson = Read-CheckedJson $viewer (Join-Path $capture 'report.json') {
        param($document)
        if ($document.model -cne 'lithium-storm-viewer-r08' -or $document.adapter.name -cne $AdapterName -or $document.adapter.backend -cne 'Vulkan' -or $document.adapter.device_type -cne 'DiscreteGpu') {
            throw 'Capture is not the R08 fixture on the exact requested discrete Vulkan adapter.'
        }
        if ($document.hardware_audio_device -ne $false -or $document.measured_DAC_latency -ne $false) { throw 'Offline capture must not claim physical audio timing.' }
    }
    if ($null -ne $captureJson) {
        $checker = Invoke-Recorded 'storm-independent-checker' $python @((Join-Path $repository 'scripts/atmosphere/check_storm_viewer.py'), $capture)
        $verified = Read-CheckedJson $checker (Join-Path $capture 'verification.json') {
            param($document)
            if ($document.passed -ne $true -or $document.model -cne 'lithium-storm-viewer-r08' -or $document.voxel_attachment_verified -ne $true) {
                throw 'Independent checker did not accept the R08 attachment, video and PCM evidence.'
            }
        }
        $report.claims.r08_sequential_capture_verified = $null -ne $verified
    }
    else {
        $steps.Add([ordered]@{ name = 'storm-independent-checker'; required = $true; status = 'skipped'; exit_code = $null; reason = 'Capture failed or its adapter/model report was rejected.' })
    }

    $report.automated_passed = @($steps | Where-Object { $_.required -and $_.status -ne 'passed' }).Count -eq 0
    if ($Interactive -and $report.automated_passed) {
        $notes = @'
# Manual storm viewer acceptance

These observations are unassessed until a person records them. Process exit 0 is
not evidence that window behavior or thunder quality passed.

| Check | Observation and result |
|---|---|
| Actual live adapter/backend from runtime output | |
| Monitor arrangement and DPI/scale factors | |
| Resize repeatedly while lightning is visible | |
| Minimize/restore; check for stale flashes or unwanted replay | |
| Move between monitors with different DPI | |
| Move/turn listener; compare open path, T wall and M unknown geometry | |
| Listen to attack, body and decay; check for wobble, distortion or repeated onset | |
| Confirm selected audio device and listening volume | |
| Overall manual result | Unassessed |

The live viewer uses its default display adapter; the exact adapter selected for
the automated captures is not forced in this mode. No DAC-latency measurement or
RTX frame-rate claim is made by this checklist.
'@
        [IO.File]::WriteAllText((Join-Path $output 'manual_acceptance.md'), $notes + "`n", $utf8)
        Write-Host 'Opening live viewer. Use Space, resize/minimize/restore, test DPI transitions and listen; record observations in manual_acceptance.md, then close the window.'
        $report.manual.launch_attempted = $true
        $live = Invoke-Recorded 'storm-live-manual' $cargo (Get-CargoArguments 'cm_storm_viewer' @('--seed', '7')) -Required $false
        $report.manual.process_exit_code = $live.exit_code
    }
    elseif ($Interactive) {
        $report.manual.note = 'Interactive launch was skipped because an automated prerequisite failed; no manual result was recorded.'
    }
    $report.status = if (-not $report.automated_passed) {
        'failed'
    } elseif ($Interactive -and $report.manual.process_exit_code -ne 0) {
        'manual-process-failed'
    } else {
        'automated-passed'
    }
}
catch {
    $report.status = 'failed'
    $report.automated_passed = $false
    $report.failure = $_.Exception.Message
    Write-Warning $report.failure
}
finally {
    $report.finished_utc = [DateTime]::UtcNow.ToString('o')
    $report.artifacts = @(Get-ChildItem -LiteralPath $output -File -Recurse | Where-Object {
        $_.FullName -ine $manifestPath
    } | ForEach-Object {
        [ordered]@{ path = [IO.Path]::GetRelativePath($output, $_.FullName); bytes = $_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
    })
    Save-Report
}

Write-Host "Acceptance result: $($report.status). Evidence: $manifestPath"
if ($report.status -ne 'automated-passed') { exit 1 }

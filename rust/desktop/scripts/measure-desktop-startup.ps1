# Windows-only development benchmark. No changes to project files or preferences
# during ordinary use. The CI-only switches operate on a disposable fixture.
param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [Parameter(Mandatory=$true)][string]$ExpectedTotal,
    [ValidateRange(5,120)][int]$TimeoutSeconds = 30,
    [switch]$SelectDamageTab,
    [switch]$StopDisposable
)
$ErrorActionPreference = 'Stop'
if (($SelectDamageTab -or $StopDisposable) -and $env:GITHUB_ACTIONS -ne 'true') {
    throw 'Automatic tab selection/termination is restricted to disposable CI runs.'
}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$scope = [System.Windows.Automation.TreeScope]::Descendants
function Find-Named($root, [string[]]$names) {
    foreach ($name in $names) {
        $condition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, $name)
        $element = $root.FindFirst($scope, $condition)
        if ($null -ne $element) { return $element }
    }
    return $null
}
function Test-Visible($element) {
    if ($null -eq $element) { return $false }
    $current = $element.Current
    return (-not $current.IsOffscreen -and $current.BoundingRectangle.Width -gt 0 -and $current.BoundingRectangle.Height -gt 0)
}
$traceCondition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'calculation-trace-button')
$tabCondition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'tab-damage')
$textCondition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Text)
$damagePattern = '(?im)(?:總傷害|Total damage)\s*[:：]?\s*' + [regex]::Escape($ExpectedTotal) + '(?:\s|$)'
$path = (Resolve-Path $Executable).Path
$timer = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $path -WorkingDirectory (Split-Path $path) -PassThru
$windowMs = $null
$selected = $false
$lastError = ''
try {
    while ($timer.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        $process.Refresh()
        if ($process.HasExited) { throw "Application exited before result; exit code $($process.ExitCode)" }
        $handle = $process.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero) {
            if ($null -eq $windowMs) { $windowMs = $timer.Elapsed.TotalMilliseconds }
            try {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
                if ($SelectDamageTab -and -not $selected) {
                    $tab = $root.FindFirst($scope, $tabCondition)
                    if ($null -eq $tab) { $tab = Find-Named $root @('傷害試算','Damage Calculation','Damage') }
                    if ((Test-Visible $tab) -and $tab.Current.IsEnabled) {
                        $pattern = $null
                        if ($tab.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$pattern)) {
                            $pattern.Invoke()
                            $selected = $true
                        } elseif ($tab.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern,[ref]$pattern)) {
                            $pattern.Select()
                            $selected = $true
                        }
                    }
                }
                # The trace button is enabled only with a completed damage
                # projection; do not count an old result or loading workspace.
                $trace = $root.FindFirst($scope, $traceCondition)
                if ($null -eq $trace) { $trace = Find-Named $root @('計算歷程顯示','Calculation history') }
                if ((Test-Visible $trace) -and $trace.Current.IsEnabled) {
                    # The HTML text report is a span per line; UI mode exposes
                    # the numeric value as its own visible accessible element.
                    $texts = $root.FindAll($scope,$textCondition)
                    foreach ($element in $texts) {
                        $name = $element.Current.Name
                        if (($name -eq $ExpectedTotal -or $name -match $damagePattern) -and (Test-Visible $element)) {
                            [pscustomobject]@{
                                executable = $path
                                first_window_ms = [math]::Round($windowMs, 3)
                                first_visible_correct_result_ms = [math]::Round($timer.Elapsed.TotalMilliseconds, 3)
                                expected_total = $ExpectedTotal
                                prepared_damage_tab = $selected
                            } | ConvertTo-Json -Compress
                            return
                        }
                    }
                }
            } catch {
                # WebView accessibility nodes may be replaced during rendering.
                $lastError = $_.Exception.Message
            }
        }
        Start-Sleep -Milliseconds 50
    }
    throw "No visible correct result within ${TimeoutSeconds}s. Window visible ms: $windowMs. Last UIA error: $lastError"
} finally {
    if ($StopDisposable -and -not $process.HasExited) {
        Start-Sleep -Milliseconds 300
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit(5000) | Out-Null
    }
}
